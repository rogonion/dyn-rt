//! `FileStoreLocator` (ADR 0011): the reference `Locator` over a directory of
//! raw nbformat v4 `.ipynb` files.
//!
//! - File boundary (load): the JSON is parsed and STRICTLY validated against
//!   the nbformat v4 structure (required keys, types, enum values per cell and
//!   output type) — invalid documents never enter memory and come back as
//!   [`LocatorError::InvalidNotebook`].
//! - In memory: the resolved cell is an open [`EntityMap`], not JSON-limited.
//!
//! `serde_json` is imported ONLY in this file (ADR 0002), behind the
//! `file-store` feature (ADR 0003).

use std::path::PathBuf;

use dyn_rt_reflect::Reflect;
use serde_json::{Map, Value as Json};

use crate::domain::nbformat::{
    CELL_EXECUTION_COUNT, CELL_ID, CELL_METADATA, CELL_OUTPUTS, CELL_SOURCE, CELL_TYPE, REF_CELL,
    REF_NOTEBOOK,
};
use crate::domain::{BoxFuture, EntityMap, Locator, LocatorError, box_reflect};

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
            validate_nbformat(&json).map_err(LocatorError::InvalidNotebook)?;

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

// ---------------------------------------------------------------------------
// Strict nbformat v4 structural validation (file boundary)
// ---------------------------------------------------------------------------

/// Validate the nbformat v4 structure: required keys, value types, and enum
/// values for the top level, each cell, and each output. Returns a
/// human-readable problem on the first violation.
fn validate_nbformat(json: &Json) -> Result<(), String> {
    let root = expect_object(json, "notebook root")?;
    match root.get("nbformat") {
        Some(Json::Number(n)) if n.as_i64() == Some(4) => {}
        _ => return Err("nbformat must be the integer 4".to_string()),
    }
    match root.get("nbformat_minor") {
        Some(Json::Number(n)) if (0..=5).contains(&n.as_i64().unwrap_or(-1)) => {}
        _ => return Err("nbformat_minor must be an integer 0..=5".to_string()),
    }
    expect_object(get(root, "metadata"), "metadata")?;
    let cells = expect_array(get(root, "cells"), "cells")?;
    for (index, cell) in cells.iter().enumerate() {
        validate_cell(cell, index)?;
    }
    Ok(())
}

fn validate_cell(cell: &Json, index: usize) -> Result<(), String> {
    let cell = expect_object(cell, &format!("cells[{index}]"))?;
    let cell_type = expect_str(get(cell, "cell_type"), &format!("cells[{index}].cell_type"))?;
    match cell_type {
        "raw" | "markdown" | "code" => {}
        other => return Err(format!("cells[{index}].cell_type: unknown {other:?}")),
    }
    expect_str(get(cell, "id"), &format!("cells[{index}].id"))?;
    source_to_string(get(cell, "source")).map_err(|e| format!("cells[{index}].source: {e}"))?;
    expect_object(get(cell, "metadata"), &format!("cells[{index}].metadata"))?;
    if cell_type == "code" {
        let outputs = expect_array(get(cell, "outputs"), &format!("cells[{index}].outputs"))?;
        for (out_index, output) in outputs.iter().enumerate() {
            validate_output(output, index, out_index)?;
        }
        match get(cell, "execution_count") {
            Json::Null => {}
            Json::Number(_) => {}
            _ => {
                return Err(format!(
                    "cells[{index}].execution_count must be an integer or null"
                ));
            }
        }
    }
    Ok(())
}

fn validate_output(output: &Json, cell_index: usize, out_index: usize) -> Result<(), String> {
    let at = format!("cells[{cell_index}].outputs[{out_index}]");
    let output = expect_object(output, &at)?;
    let output_type = expect_str(get(output, "output_type"), &format!("{at}.output_type"))?;
    match output_type {
        "stream" => {
            match expect_str(get(output, "name"), &format!("{at}.name"))? {
                "stdout" | "stderr" => {}
                other => return Err(format!("{at}.name: unknown {other:?}")),
            }
            source_to_string(get(output, "text")).map_err(|e| format!("{at}.text: {e}"))?;
        }
        "error" => {
            expect_str(get(output, "ename"), &format!("{at}.ename"))?;
            expect_str(get(output, "evalue"), &format!("{at}.evalue"))?;
            expect_array(get(output, "traceback"), &format!("{at}.traceback"))?;
        }
        "display_data" | "execute_result" => {
            expect_object(get(output, "data"), &format!("{at}.data"))?;
            expect_object(get(output, "metadata"), &format!("{at}.metadata"))?;
            if output_type == "execute_result"
                && !matches!(get(output, "execution_count"), Json::Number(_))
            {
                return Err(format!("{at}.execution_count must be an integer"));
            }
        }
        other => return Err(format!("{at}.output_type: unknown {other:?}")),
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Small explicit JSON shape helpers
// ---------------------------------------------------------------------------

/// Map lookup that yields JSON null for a missing key — validation then
/// reports the missing key explicitly instead of panicking on the index.
fn get<'a>(map: &'a Map<String, Json>, key: &str) -> &'a Json {
    static NULL: Json = Json::Null;
    map.get(key).unwrap_or(&NULL)
}

fn expect_object<'a>(value: &'a Json, what: &str) -> Result<&'a Map<String, Json>, String> {
    value
        .as_object()
        .ok_or_else(|| format!("{what} must be an object"))
}

fn expect_array<'a>(value: &'a Json, what: &str) -> Result<&'a Vec<Json>, String> {
    value
        .as_array()
        .ok_or_else(|| format!("{what} must be an array"))
}

fn expect_str<'a>(value: &'a Json, what: &str) -> Result<&'a str, String> {
    value
        .as_str()
        .ok_or_else(|| format!("{what} must be a string"))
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
