//! The serde_json adapter (feature `serde-json`): implements the
//! [`NotebookCodec`] port, converting between the pure-JSON `EntityMap` tree
//! and `serde_json::Value` (which itself implements `Reflect` via
//! `dyn-rt-reflect/serde-json`). Only JSON-representable shapes cross the
//! boundary: maps, sequences, strings, numbers, bools, and null (the unit
//! scalar). Structs/enums/unknowns are a codec error on the way out.

use dyn_rt_reflect::{
    EntityMap, Reflect, ReflectKind, as_indirection, as_map, as_sequence, box_reflect, kind_of,
};
use serde_json::{Map, Number, Value};

use crate::domain::{JsonSeq, Notebook, NotebookCodec};
use crate::error::JupyterProtocolError;

/// The `serde_json`-backed notebook codec.
#[derive(Debug, Clone, Copy, Default)]
pub struct SerdeJsonNotebookCodec;

impl NotebookCodec for SerdeJsonNotebookCodec {
    fn from_json(&self, text: &str) -> Result<Notebook, JupyterProtocolError> {
        let value: Value =
            serde_json::from_str(text).map_err(|err| JupyterProtocolError::Codec {
                message: format!("invalid JSON: {err}"),
            })?;
        let map = reflect_from_value(&value)?;
        let map = map
            .reflect_as_any()
            .downcast_ref::<EntityMap>()
            .cloned()
            .ok_or_else(|| JupyterProtocolError::Codec {
                message: "notebook JSON root is not an object".to_string(),
            })?;
        Ok(Notebook::from_map(map))
    }

    fn to_json(&self, notebook: &Notebook) -> Result<String, JupyterProtocolError> {
        let value = value_from_reflect(notebook.map())?;
        serde_json::to_string_pretty(&value).map_err(|err| JupyterProtocolError::Codec {
            message: format!("serialization failed: {err}"),
        })
    }
}

/// serde_json::Value -> a pure-JSON reflect tree (EntityMap / Vec / scalars / unit).
fn reflect_from_value(value: &Value) -> Result<Box<dyn Reflect>, JupyterProtocolError> {
    let codec = |message: String| JupyterProtocolError::Codec { message };
    match value {
        Value::Null => Ok(box_reflect(())),
        Value::Bool(b) => Ok(box_reflect(*b)),
        Value::Number(n) => {
            if let Some(i) = n.as_i64() {
                Ok(box_reflect(i))
            } else if let Some(f) = n.as_f64() {
                Ok(box_reflect(f))
            } else {
                Err(codec(format!("unsupported JSON number: {n}")))
            }
        }
        Value::String(s) => Ok(box_reflect(s.clone())),
        Value::Array(items) => {
            // JsonSeq (not Vec<Box<dyn Reflect>>): element-wise cloneable
            let mut out = JsonSeq(Vec::with_capacity(items.len()));
            for item in items {
                out.push(reflect_from_value(item)?);
            }
            Ok(box_reflect(out))
        }
        Value::Object(entries) => {
            let mut map = EntityMap::new();
            for (key, val) in entries {
                map.insert(key, reflect_from_value(val)?);
            }
            Ok(box_reflect(map))
        }
    }
}

/// reflect tree -> serde_json::Value. Indirections are unwrapped; anything
/// that is not a JSON shape (struct/enum/unknown, non-string map keys) is a
/// codec error.
fn value_from_reflect(value: &dyn Reflect) -> Result<Value, JupyterProtocolError> {
    let codec = |message: String| JupyterProtocolError::Codec { message };
    let mut current = value;
    while let Some(indirection) = as_indirection(current) {
        match indirection.reflect_inner_ref() {
            Some(inner) => current = inner,
            None => {
                return Err(codec(
                    "indirection with no inner value is not JSON".to_string(),
                ));
            }
        }
    }
    match kind_of(current) {
        ReflectKind::Scalar => scalar_to_value(current),
        ReflectKind::Sequence => {
            let seq = as_sequence(current).expect("kind said sequence");
            let mut items = Vec::with_capacity(seq.reflect_length());
            for item in seq.reflect_iter() {
                items.push(value_from_reflect(item)?);
            }
            Ok(Value::Array(items))
        }
        ReflectKind::Map => {
            let map = as_map(current).expect("kind said map");
            let mut object = Map::new();
            for (key, val) in map.reflect_iter() {
                let key_string = key
                    .reflect_scalar_string()
                    .ok_or_else(|| codec("map key is not a string".to_string()))?;
                object.insert(key_string, value_from_reflect(val)?);
            }
            Ok(Value::Object(object))
        }
        other => Err(codec(format!(
            "{other:?} is not a JSON-representable shape",
        ))),
    }
}

fn scalar_to_value(value: &dyn Reflect) -> Result<Value, JupyterProtocolError> {
    if let Some(b) = value.reflect_scalar_bool() {
        return Ok(Value::Bool(b));
    }
    if let Some(i) = value.reflect_scalar_i64() {
        return Ok(Value::Number(Number::from(i)));
    }
    if let Some(f) = value.reflect_scalar_f64() {
        return Number::from_f64(f)
            .map(Value::Number)
            .ok_or_else(|| JupyterProtocolError::Codec {
                message: format!("f64 {f} is not representable as a JSON number"),
            });
    }
    // the unit scalar is JSON null (its stable string is "null")
    if value.reflect_type_name() == "unit" {
        return Ok(Value::Null);
    }
    if let Some(s) = value.reflect_scalar_string() {
        return Ok(Value::String(s));
    }
    Err(JupyterProtocolError::Codec {
        message: format!(
            "scalar {} is not JSON-representable",
            value.reflect_type_name()
        ),
    })
}
