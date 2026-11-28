//! Helpers shared by the reflect test suites (each suite file is its own test
//! crate, so this module is included per crate).
#![allow(dead_code, unused_macros, unused_imports)]

use dyn_rt_reflect::{Reflect, ReflectError};
use serde_json::Value;

/// Build an object value from entries (duplicate keys replace in place).
pub fn obj(entries: Vec<(&str, Value)>) -> Value {
    let mut map = serde_json::Map::new();
    for (key, value) in entries {
        map.insert(key.to_string(), value);
    }
    Value::Object(map)
}

/// Build an array value.
pub fn arr(items: Vec<Value>) -> Value {
    Value::Array(items)
}

/// Downcast a reflected value back to the JSON `Value` (panics if not one).
pub fn value_of(reflected: &dyn Reflect) -> &Value {
    reflected
        .reflect_as_any()
        .downcast_ref::<Value>()
        .expect("reflected value is a Value")
}

/// The variant name of a ReflectError, for expected-vs-got reporting.
pub fn error_kind(err: &ReflectError) -> &'static str {
    match err {
        ReflectError::UnsupportedOperation { .. } => "UnsupportedOperation",
        ReflectError::KeyNotFound { .. } => "KeyNotFound",
        ReflectError::IndexOutOfBounds { .. } => "IndexOutOfBounds",
        ReflectError::ShapeMismatch { .. } => "ShapeMismatch",
        ReflectError::InnerBorrowFailed { .. } => "InnerBorrowFailed",
        ReflectError::InnerNotProvided { .. } => "InnerNotProvided",
        ReflectError::UnknownVariant { .. } => "UnknownVariant",
        _ => "Other",
    }
}
