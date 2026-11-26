//! `FileStoreLocator` (ADR 0011): the reference `Locator` over a directory of
//! raw nbformat v4 `.ipynb` files.
//!
//! - File boundary (load): the JSON is parsed and validated against the
//!   OFFICIAL nbformat v4 JSON Schema — checked in, versioned, `$ref`s intact,
//!   at `libs/schemas/nbformat/v4/nbformat.v4.schema.json` (upstream provenance in
//!   `libs/schemas/nbformat/v4/nbformat.v4.schema.json.source`). Invalid documents never enter
//!   memory and come back as [`LocatorError::InvalidNotebook`].
//! - The same validator also runs on IN-MEMORY reflected structures:
//!   [`validate_notebook`] converts any `&dyn Reflect` document to JSON
//!   (values that are not JSON-representable, e.g. `Native` payloads, are an
//!   explicit error — never silently dropped) and validates that.
//! - In memory, the resolved cell is an open [`EntityMap`], not JSON-limited.
//!
//! `serde_json` and `jsonschema` are imported ONLY in this file (ADR 0002),
//! behind the `file-store` feature (ADR 0003).

use std::path::PathBuf;
use std::sync::OnceLock;

use dyn_rt_reflect::{Reflect, as_sequence};
use serde_json::{Map, Value as Json};

use crate::domain::nbformat::{
    CELL_EXECUTION_COUNT, CELL_ID, CELL_METADATA, CELL_OUTPUTS, CELL_SOURCE, CELL_TYPE, REF_CELL,
    REF_NOTEBOOK,
};
use crate::domain::{BoxFuture, EntityMap, Locator, LocatorError, box_reflect};

/// The official nbformat v4 JSON Schema (draft-04, with `$ref`s), checked in
/// and versioned — see `libs/schemas/nbformat/v4/nbformat.v4.schema.json.source` for upstream
/// provenance.
pub const NBFORMAT_V4_SCHEMA_JSON: &str =
    include_str!("../../../../../schemas/nbformat/v4/nbformat.v4.schema.json");

/// The compiled official nbformat v4 validator, built once.
fn nbformat_validator() -> Result<&'static jsonschema::Validator, LocatorError> {
    static VALIDATOR: OnceLock<Result<jsonschema::Validator, String>> = OnceLock::new();
    VALIDATOR
        .get_or_init(|| {
            let schema: Json =
                serde_json::from_str(NBFORMAT_V4_SCHEMA_JSON).map_err(|err| err.to_string())?;
            jsonschema::validator_for(&schema).map_err(|err| err.to_string())
        })
        .as_ref()
        .map_err(|err| {
            LocatorError::InvalidNotebook(format!("nbformat schema asset is broken: {err}"))
        })
}

/// Validate a parsed notebook JSON document against the official nbformat v4
/// schema (the serde/JSON side of the boundary).
pub fn validate_notebook_json(json: &Json) -> Result<(), LocatorError> {
    let validator = nbformat_validator()?;
    let errors: Vec<String> = validator
        .iter_errors(json)
        .map(|err| err.to_string())
        .collect();
    if errors.is_empty() {
        Ok(())
    } else {
        Err(LocatorError::InvalidNotebook(errors.join("; ")))
    }
}

/// Validate an in-memory reflected notebook document (e.g. an [`EntityMap`])
/// against the same official schema — the document is first converted to
/// JSON; values that cannot cross the wire (e.g. `Native` payloads) are an
/// explicit error, never silently dropped.
pub fn validate_notebook(doc: &dyn Reflect) -> Result<(), LocatorError> {
    let json = reflect_to_json(doc).map_err(LocatorError::InvalidNotebook)?;
    validate_notebook_json(&json)
}

/// A `Locator` backed by a root directory of `.ipynb` files. References are
/// relative paths inside the root: `{notebook: "sub/nb.ipynb", cell: …}`.
pub struct FileStoreLocator {
    pub root: PathBuf,
}

impl FileStoreLocator {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        FileStoreLocator { root: root.into() }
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

impl Locator for FileStoreLocator {
    fn locate<'a>(
        &'a self,
        reference: &'a EntityMap,
    ) -> BoxFuture<'a, Result<EntityMap, LocatorError>> {
        Box::pin(async move {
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
        })
    }
}

// ---------------------------------------------------------------------------
// nbformat v4 → open entity
// ---------------------------------------------------------------------------

/// Convert a validated nbformat cell JSON object into the resolved-cell
/// entity. `source` is normalized to a single string (nbformat allows a
/// string or an array of lines); `null` execution_count becomes unit.
fn cell_to_entity(cell: &Map<String, Json>) -> EntityMap {
    let mut entity = EntityMap::new();
    entity.insert(
        CELL_TYPE,
        box_reflect(get(cell, CELL_TYPE).as_str().unwrap_or("").to_string()),
    );
    entity.insert(
        CELL_ID,
        box_reflect(get(cell, CELL_ID).as_str().unwrap_or("").to_string()),
    );
    entity.insert(
        CELL_SOURCE,
        box_reflect(source_to_string(get(cell, CELL_SOURCE)).unwrap_or_default()),
    );
    entity.insert(CELL_METADATA, json_to_reflect(get(cell, CELL_METADATA)));
    if get(cell, CELL_TYPE).as_str() == Some("code") {
        entity.insert(CELL_OUTPUTS, json_to_reflect(get(cell, CELL_OUTPUTS)));
        let count = get(cell, CELL_EXECUTION_COUNT);
        if count.is_null() {
            entity.insert(CELL_EXECUTION_COUNT, box_reflect(()));
        } else {
            entity.insert(
                CELL_EXECUTION_COUNT,
                box_reflect(count.as_i64().unwrap_or(0)),
            );
        }
    }
    entity
}

/// Any JSON value → a reflected value (null → unit, object → EntityMap).
fn json_to_reflect(value: &Json) -> Box<dyn Reflect> {
    match value {
        Json::Null => box_reflect(()),
        Json::Bool(b) => box_reflect(*b),
        Json::Number(n) => {
            if let Some(i) = n.as_i64() {
                box_reflect(i)
            } else {
                box_reflect(n.as_f64().unwrap_or(0.0))
            }
        }
        Json::String(s) => box_reflect(s.clone()),
        Json::Array(items) => box_reflect(
            items
                .iter()
                .map(json_to_reflect)
                .collect::<Vec<Box<dyn Reflect>>>(),
        ),
        Json::Object(map) => {
            let mut entity = EntityMap::new();
            for (key, val) in map {
                entity.insert(key, json_to_reflect(val));
            }
            box_reflect(entity)
        }
    }
}

/// Any reflected value → JSON, for validating in-memory documents at the
/// file-boundary schema. Only JSON-representable values cross; anything else
/// (e.g. a `Native` payload) is an explicit error.
fn reflect_to_json(value: &dyn Reflect) -> Result<Json, String> {
    if let Some(map) = value.reflect_as_any().downcast_ref::<EntityMap>() {
        let mut object = Map::new();
        for (key, val) in map.iter() {
            object.insert(key.to_string(), reflect_to_json(val)?);
        }
        return Ok(Json::Object(object));
    }
    if let Some(s) = value.reflect_as_any().downcast_ref::<String>() {
        return Ok(Json::String(s.clone()));
    }
    if let Some(i) = value.reflect_scalar_i64() {
        return Ok(Json::Number(i.into()));
    }
    if let Some(f) = value.reflect_scalar_f64() {
        return serde_json::Number::from_f64(f)
            .map(Json::Number)
            .ok_or_else(|| format!("non-finite number {f}"));
    }
    if let Some(b) = value.reflect_scalar_bool() {
        return Ok(Json::Bool(b));
    }
    if value.reflect_as_any().is::<()>() {
        return Ok(Json::Null);
    }
    if let Some(seq) = as_sequence(value) {
        let mut items = Vec::new();
        for item in seq.reflect_iter() {
            items.push(reflect_to_json(item)?);
        }
        return Ok(Json::Array(items));
    }
    Err(format!(
        "value of type {} is not JSON-representable at the file boundary",
        value.reflect_type_name()
    ))
}

// ---------------------------------------------------------------------------
// Small explicit JSON shape helpers
// ---------------------------------------------------------------------------

/// Map lookup that yields JSON null for a missing key (validation has
/// already run, so a missing key here means "absent", not an error).
fn get<'a>(map: &'a Map<String, Json>, key: &str) -> &'a Json {
    static NULL: Json = Json::Null;
    map.get(key).unwrap_or(&NULL)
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
