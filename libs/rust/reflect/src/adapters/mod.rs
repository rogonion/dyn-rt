//! Reflect adapters: `impl Reflect` for std types and — behind the
//! `serde-json` / `serde-yaml` / `serde-toml` features — the serde `Value`
//! types of those formats (the crate's JSON/YAML/TOML value representations).
//!
//! Layout: `built_in/` holds the std-type adapters organized by the shape
//! trait they implement (scalar / sequence / map / enum / indirection /
//! struct / unknown), one file per type with shared macros in the category
//! `mod.rs`. `extensions/` holds the external-crate adapters, imported only
//! there and only when the consumer opts in (ADR 0002/0003). This root keeps
//! the shared helpers (`unsupported`, `into_t`, `cloned_t`) and the public
//! re-exports.

pub mod built_in;
pub mod extensions;

use std::any::{Any, type_name};

use crate::domain::Reflect;
use crate::error::ReflectError;

pub use built_in::map::entity_map::{EntityMap, box_reflect};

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
