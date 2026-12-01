//! `NotebookFileStoreLocator` (ADR 0011): the reference `Locator` over a
//! directory of raw nbformat v4 `.ipynb` files — the "notebook file store".
//!
//! - File boundary (load): the JSON is parsed and validated against the
//!   OFFICIAL nbformat v4 JSON Schema via [`crate::adapters::server::file_store::nbformat`] —
//!   invalid documents never enter memory and come back as
//!   [`LocatorError::InvalidNotebook`].
//! - In memory: the resolved cell is an open [`EntityMap`], not JSON-limited.
//!
//! `serde_json` is imported ONLY in this file (ADR 0002), behind the
//! `file-store` feature (ADR 0003).

use std::path::PathBuf;

use async_trait::async_trait;
use serde_json::{Map, Value as Json};

use crate::adapters::server::file_store::nbformat::{
    get_json, json_to_reflect, validate_notebook_json,
};
use crate::domain::wire::{
    CELL_EXECUTION_COUNT, CELL_ID, CELL_METADATA, CELL_OUTPUTS, CELL_SOURCE, CELL_TYPE,
    DYNRT_CONTRACT, DYNRT_FN, DYNRT_METADATA, REF_CELL, REF_NOTEBOOK,
};
use crate::domain::{EntityMap, Locator, LocatorError, box_reflect};

/// A `Locator` backed by a root directory of `.ipynb` notebook files.
/// References are relative paths inside the root:
/// `{notebook: "sub/nb.ipynb", cell: …}`.
pub struct NotebookFileStoreLocator {
    pub root: PathBuf,
}

impl NotebookFileStoreLocator {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        NotebookFileStoreLocator { root: root.into() }
    }

    /// Map a reference's `notebook` to a path inside the root. Absolute
    /// paths, `..` segments and non-file schemes (`s3://…`) are rejected as
    /// unsupported — this locator only serves local files.
    fn reference_path(&self, reference: &EntityMap) -> Result<PathBuf, LocatorError> {
        let notebook = reference.get_str(REF_NOTEBOOK).ok_or_else(|| {
            LocatorError::UnsupportedReference("reference missing 'notebook'".to_string())
        })?;
        if notebook.contains("://") {
            return Err(LocatorError::UnsupportedReference(format!(
                "non-file scheme in {notebook:?}"
            )));
        }
        let path = PathBuf::from(notebook);
        if path.is_absolute() || notebook.split(['/', '\\']).any(|seg| seg == "..") {
            return Err(LocatorError::UnsupportedReference(format!(
                "notebook path must be relative inside the store root: {notebook:?}"
            )));
        }
        Ok(self.root.join(path))
    }
}

#[async_trait(?Send)]
impl Locator for NotebookFileStoreLocator {
    fn id(&self) -> &str {
        "notebook-file-store"
    }

    async fn locate(&self, reference: &EntityMap) -> Result<EntityMap, LocatorError> {
        let path = self.reference_path(reference)?;
        let text = std::fs::read_to_string(&path)
            .map_err(|err| LocatorError::NotFound(format!("{}: {err}", path.display())))?;
        let json: Json = serde_json::from_str(&text)
            .map_err(|err| LocatorError::InvalidNotebook(err.to_string()))?;
        validate_notebook_json(&json)?;

        let cells = json.get("cells").and_then(Json::as_array).ok_or_else(|| {
            LocatorError::InvalidNotebook("validated doc has no cells array".to_string())
        })?;
        let selector = reference.get(REF_CELL).ok_or_else(|| {
            LocatorError::UnsupportedReference("reference missing 'cell'".to_string())
        })?;
        // the cell selector is either an index (integer) or a cell id (string)
        let cell = if let Some(index) = selector.reflect_scalar_i64() {
            cells.get(index as usize)
        } else if let Some(id) = selector.reflect_as_any().downcast_ref::<String>() {
            cells
                .iter()
                .find(|cell| cell.get(CELL_ID).and_then(Json::as_str) == Some(id.as_str()))
        } else {
            None
        };
        let cell = cell.ok_or_else(|| {
            LocatorError::NotFound(format!(
                "{} has no cell {}",
                path.display(),
                selector.reflect_type_name()
            ))
        })?;
        Ok(cell_to_entity(
            cell.as_object().expect("validated cell is an object"),
        ))
    }
}

// ---------------------------------------------------------------------------
// nbformat v4 cell → resolved-cell entity
// ---------------------------------------------------------------------------

/// Convert a validated nbformat cell JSON object into the resolved-cell
/// entity. `source` is normalized to a single string (nbformat allows a
/// string or an array of lines); `null` execution_count becomes unit.
fn cell_to_entity(cell: &Map<String, Json>) -> EntityMap {
    let mut entity = EntityMap::new();
    entity.insert(
        CELL_TYPE,
        box_reflect(get_json(cell, CELL_TYPE).as_str().unwrap_or("").to_string()),
    );
    entity.insert(
        CELL_ID,
        box_reflect(get_json(cell, CELL_ID).as_str().unwrap_or("").to_string()),
    );
    entity.insert(
        CELL_SOURCE,
        box_reflect(source_to_string(get_json(cell, CELL_SOURCE)).unwrap_or_default()),
    );
    entity.insert(
        CELL_METADATA,
        json_to_reflect(get_json(cell, CELL_METADATA)),
    );
    if get_json(cell, CELL_TYPE).as_str() == Some("code") {
        entity.insert(CELL_OUTPUTS, json_to_reflect(get_json(cell, CELL_OUTPUTS)));
        let count = get_json(cell, CELL_EXECUTION_COUNT);
        if count.is_null() {
            entity.insert(CELL_EXECUTION_COUNT, box_reflect(()));
        } else {
            entity.insert(
                CELL_EXECUTION_COUNT,
                box_reflect(count.as_i64().unwrap_or(0)),
            );
        }
    }
    apply_contract_loader_rule(&mut entity);
    entity
}

/// Loader rule: a cell whose `metadata.dynrt.fn` is set is a callable — set
/// `metadata.dynrt.contract = "fn"` unless a contract is already present.
/// Cells without `fn` keep the default `script` kind.
fn apply_contract_loader_rule(entity: &mut EntityMap) {
    let Some(metadata) = entity
        .get_mut(CELL_METADATA)
        .and_then(|value| value.reflect_as_any_mut().downcast_mut::<EntityMap>())
    else {
        return;
    };
    let Some(dynrt) = metadata
        .get_mut(DYNRT_METADATA)
        .and_then(|value| value.reflect_as_any_mut().downcast_mut::<EntityMap>())
    else {
        return;
    };
    let has_fn = dynrt.contains_key(DYNRT_FN);
    let has_contract = dynrt.contains_key(DYNRT_CONTRACT);
    if has_fn && !has_contract {
        dynrt.insert(DYNRT_CONTRACT, box_reflect("fn".to_string()));
    }
}

/// nbformat `source`/`text`: a string or an array of line strings (joined
/// as-is — multiline entries already carry their trailing newline).
fn source_to_string(value: &Json) -> Result<String, String> {
    match value {
        Json::String(s) => Ok(s.clone()),
        Json::Array(lines) => {
            let mut out = String::new();
            for line in lines {
                match line.as_str() {
                    Some(s) => out.push_str(s),
                    None => return Err("must be a string or an array of strings".to_string()),
                }
            }
            Ok(out)
        }
        _ => Err("must be a string or an array of strings".to_string()),
    }
}
