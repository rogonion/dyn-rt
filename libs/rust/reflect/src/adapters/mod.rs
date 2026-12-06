//! Reflect adapters: `impl Reflect` for std types and — behind the
//! `serde-json` / `serde-yaml` / `serde-toml` features — the serde `Value`
//! types of those formats (the crate's JSON/YAML/TOML value representations).
//! One file per [`crate::domain::ReflectKind`] (ADR 0008), so the folder
//! listing shows which built-in types are covered. External crates are
//! imported only here, and only when the consumer opts in (ADR 0002/0003):
//! `serde_json` in `serde_json.rs`, `serde_yaml` in `serde_yaml.rs`, `toml` in
//! `serde_toml.rs`.

pub mod entity;
pub mod enum_shape;
pub mod indirection;
pub mod map;
pub mod scalar;
pub mod sequence;
#[cfg(feature = "serde-json")]
pub mod serde_json;
#[cfg(feature = "serde-toml")]
pub mod serde_toml;
#[cfg(feature = "serde-yaml")]
pub mod serde_yaml;
pub mod tuple;
pub mod unknown;

use std::any::{Any, type_name};

use crate::domain::Reflect;
use crate::error::ReflectError;

pub use entity::{EntityMap, box_reflect};

pub(crate) fn unsupported(operation: &'static str, type_name: &str) -> ReflectError {
    ReflectError::UnsupportedOperation {
        operation,
        type_name: type_name.to_string(),
    }
}

/// Downcast a boxed reflected value into a concrete `T`.
pub(crate) fn into_t<T: Reflect>(value: Box<dyn Reflect>) -> Result<T, ReflectError> {
    let found = value.reflect_type_name().to_string();
    // downcast through the TRANSPARENT as_any view (a Box<dyn Reflect> wrapper
    // delegates), then clone the found reference into an owned T — this works
    // regardless of how many box layers the value carries
    let reference =
        value
            .reflect_as_any()
            .downcast_ref::<T>()
            .ok_or_else(|| ReflectError::ShapeMismatch {
                operation: "into_t",
                target: type_name::<T>().to_string(),
                source: found,
            })?;
    Ok(cloned_t::<T>(reference))
}

/// Structural clone of a `T` out of a reflected value.
pub(crate) fn cloned_t<T: Reflect>(value: &dyn Reflect) -> T {
    let cloned: Box<dyn Any> = value.reflect_clone().reflect_into_any();
    *cloned
        .downcast::<T>()
        .expect("reflect_clone returns the same concrete type")
}
