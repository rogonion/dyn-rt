//! General-purpose nbformat v4 support (ADR 0011): the official schema and
//! validation over ANY document form — parsed JSON or in-memory reflected
//! entities — plus the JSON ↔ reflected bridge. Not tied to any one port;
//! `locators/notebook_file_store.rs` uses it at the file boundary.
//!
//! `serde_json` and `jsonschema` are imported ONLY in this file (and the
//! locator that reuses it) behind the `file-store` feature (ADR 0002/0003).

use std::sync::OnceLock;

use dyn_rt_reflect::{Reflect, as_sequence};
use serde_json::{Map, Value as Json};

use crate::domain::{EntityMap, box_reflect};

/// The file-store adapter's own closed error enum (ADR 0002): the absorbed
/// `LocatorError` is gone with the execution core; schema validation at the
/// file boundary reports this instead.
#[non_exhaustive]
#[derive(Debug)]
pub enum NbformatError {
    /// The notebook document violates the official nbformat v4 schema (or the
    /// dynrt v1 extension schema).
    InvalidNotebook(String),
    /// Adapter-defined failure, boxed; downcast via `Error::source()`.
    Adapter(Box<dyn std::error::Error>),
}

impl std::fmt::Display for NbformatError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            NbformatError::InvalidNotebook(msg) => write!(f, "invalid notebook: {msg}"),
            NbformatError::Adapter(err) => write!(f, "adapter error: {err}"),
        }
    }
}

impl std::error::Error for NbformatError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            NbformatError::Adapter(err) => Some(err.as_ref()),
            _ => None,
        }
    }
}

/// The official nbformat v4 JSON Schema (draft-04, with `$ref`s), checked in
/// and versioned under `libs/schemas/nbformat/v4/` (shared with the TS port)
/// — see `nbformat.v4.schema.json.source` there for upstream provenance.
pub const NBFORMAT_V4_SCHEMA_JSON: &str =
    include_str!("../../../../../../schemas/nbformat/v4/nbformat.v4.schema.json");

/// The dyn-rt v1 extension schema (`metadata.dynrt` fragment), checked in and
/// versioned under `libs/schemas/dynrt/v1/` (shared with the TS port) — see the
/// README there for the full asset set (cells, references, descriptors, hooks).
pub const DYNRT_V1_SCHEMA_JSON: &str =
    include_str!("../../../../../../schemas/dynrt/v1/dynrt.v1.schema.json");

/// The compiled official nbformat v4 validator, built once.
fn nbformat_validator() -> Result<&'static jsonschema::Validator, NbformatError> {
    static VALIDATOR: OnceLock<Result<jsonschema::Validator, String>> = OnceLock::new();
    VALIDATOR
        .get_or_init(|| {
            let schema: Json =
                serde_json::from_str(NBFORMAT_V4_SCHEMA_JSON).map_err(|err| err.to_string())?;
            jsonschema::validator_for(&schema).map_err(|err| err.to_string())
        })
        .as_ref()
        .map_err(|err| {
            NbformatError::InvalidNotebook(format!("nbformat schema asset is broken: {err}"))
        })
}

/// Validate a parsed notebook JSON document against the official nbformat v4
/// schema (the serde/JSON side of the boundary).
pub fn validate_notebook_json(json: &Json) -> Result<(), NbformatError> {
    let validator = nbformat_validator()?;
    let errors: Vec<String> = validator
        .iter_errors(json)
        .map(|err| err.to_string())
        .collect();
    if errors.is_empty() {
        Ok(())
    } else {
        Err(NbformatError::InvalidNotebook(errors.join("; ")))
    }
}

/// Compile any checked-in schema asset and validate `json` against it — the
/// generic entry point for the `libs/schemas/dynrt/v1/` assets (references,
/// descriptors, hooks, extended cells).
pub fn validate_json(schema_json: &str, json: &Json) -> Result<(), String> {
    let schema: Json = serde_json::from_str(schema_json).map_err(|err| err.to_string())?;
    let validator = jsonschema::validator_for(&schema).map_err(|err| err.to_string())?;
    let errors: Vec<String> = validator
        .iter_errors(json)
        .map(|err| err.to_string())
        .collect();
    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors.join("; "))
    }
}

/// Validate a `metadata.dynrt` fragment against the dyn-rt v1 extension schema.
pub fn validate_dynrt_metadata(json: &Json) -> Result<(), NbformatError> {
    validate_json(DYNRT_V1_SCHEMA_JSON, json).map_err(NbformatError::InvalidNotebook)
}

/// Validate an in-memory reflected notebook document (e.g. an [`EntityMap`])
/// against the same official schema — the document is first converted to
/// JSON; values that cannot cross the wire (e.g. `Native` payloads) are an
/// explicit error, never silently dropped.
pub fn validate_notebook(doc: &dyn Reflect) -> Result<(), NbformatError> {
    let json = reflect_to_json(doc).map_err(NbformatError::InvalidNotebook)?;
    validate_notebook_json(&json)
}

/// Any JSON value → a reflected value (null → unit, object → EntityMap).
pub fn json_to_reflect(value: &Json) -> Box<dyn Reflect> {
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

/// Any reflected value → JSON, for validating in-memory documents against
/// the file-boundary schema. Only JSON-representable values cross; anything
/// else (e.g. a `Native` payload) is an explicit error.
pub fn reflect_to_json(value: &dyn Reflect) -> Result<Json, String> {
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
