//! The DEFAULT validator implementation: check a reflected value against a
//! target `TypeInfo` without any schema entity (ADR 0014). Used as the
//! fallback when no validator-registry entry matches a path, and callable
//! from custom registry handlers.
//!
//! A value validates when it has the target's concrete type, or when the
//! target is scalar and the source is a coercible scalar (string <-> number
//! <-> bool). Everything else fails with [`SchemaError::ValidationFailed`].

use dyn_rt_reflect::{Reflect, ReflectKind, TypeInfo};

use crate::domain::SchemaError;

/// Validate `data` against the target `type_info` (default validator).
pub fn validate_by_type_info(
    data: &dyn Reflect,
    target: &'static TypeInfo,
    path: &str,
) -> Result<(), SchemaError> {
    if data.reflect_as_any().type_id() == target.type_id {
        return Ok(());
    }
    if target.kind == ReflectKind::Scalar {
        // a scalar target accepts any coercible scalar source
        let coercible = data.reflect_scalar_i64().is_some()
            || data.reflect_scalar_f64().is_some()
            || data.reflect_scalar_bool().is_some()
            || data.reflect_scalar_string().is_some();
        if coercible {
            return Ok(());
        }
    }
    Err(SchemaError::ValidationFailed {
        path: path.to_string(),
        message: format!(
            "type '{}' does not match target '{}'",
            data.reflect_type_name(),
            target.type_name
        ),
    })
}
