//! The DEFAULT converter implementation: coerce a reflected value into a
//! target `TypeInfo` without any schema entity (ADR 0014). Used as the
//! fallback when no converter-registry entry matches a path (e.g. in
//! manipulation's `set` when no runtime is given), and callable from custom
//! registry handlers.
//!
//! Same concrete type: clone as-is. Scalar target: go-style scalar coercions
//! (string <-> number <-> bool, ported from go-json's convertTo* helpers).
//! Any other target: pass-through clone (the caller applies it onto the
//! destination via `reflect_apply`).

use std::any::TypeId;

use dyn_rt_reflect::{Reflect, ReflectKind, TypeInfo};
use dyn_rt_shared::{Number, Value};

use crate::error::SchemaError;

/// Convert `source` into the target `type_info`, producing an owned value.
pub fn convert_by_type_info(
    source: &dyn Reflect,
    target: &'static TypeInfo,
) -> Result<Box<dyn Reflect>, SchemaError> {
    let fail = |message: String| SchemaError::ConversionFailed {
        path: "<by-type>".to_string(),
        attempts: vec![message],
    };
    if source.reflect_as_any().type_id() == target.type_id {
        return Ok(source.reflect_clone());
    }
    if target.kind == ReflectKind::Scalar {
        return convert_scalar(source, target).map_err(fail);
    }
    // non-scalar target without a registry entry: pass-through
    Ok(source.reflect_clone())
}

/// Scalar coercion of `source` into the scalar `target` type (port of go's
/// convertTo{Int,Uint,Float,String,Bool} + the json `Value` variants).
fn convert_scalar(
    source: &dyn Reflect,
    target: &'static TypeInfo,
) -> Result<Box<dyn Reflect>, String> {
    let tid = target.type_id;

    macro_rules! int_target {
        ($($t:ty),*) => {
            $(if tid == TypeId::of::<$t>() {
                let value = to_i64(source)?;
                return Ok(Box::new(value as $t));
            })*
        };
    }
    macro_rules! uint_target {
        ($($t:ty),*) => {
            $(if tid == TypeId::of::<$t>() {
                let value = to_u64(source)?;
                return Ok(Box::new(value as $t));
            })*
        };
    }

    int_target!(i8, i16, i32, i64, isize);
    uint_target!(u8, u16, u32, u64, usize);

    if tid == TypeId::of::<f32>() || tid == TypeId::of::<f64>() {
        let value = to_f64(source)?;
        return Ok(if tid == TypeId::of::<f32>() {
            Box::new(value as f32)
        } else {
            Box::new(value)
        });
    }
    if tid == TypeId::of::<bool>() {
        return Ok(Box::new(to_bool(source)?));
    }
    if tid == TypeId::of::<char>() {
        let string = to_string(source)?;
        let ch = string
            .chars()
            .next()
            .ok_or_else(|| "cannot convert empty string to char".to_string())?;
        return Ok(Box::new(ch));
    }
    if tid == TypeId::of::<String>() {
        return Ok(Box::new(to_string(source)?));
    }
    if tid == TypeId::of::<Value>() {
        // produce the matching Value variant from the source scalar
        if let Some(number) = to_number(source) {
            return Ok(Box::new(Value::Number(number)));
        }
        if let Some(b) = source.reflect_scalar_bool() {
            return Ok(Box::new(Value::Bool(b)));
        }
        if let Some(s) = source.reflect_scalar_string() {
            return Ok(Box::new(Value::String(s)));
        }
        return Ok(Box::new(Value::Null));
    }
    Err(format!(
        "unsupported scalar target type '{}'",
        target.type_name
    ))
}

/// Source as i64 (port of convertToInt): integers, floats, bools, strings.
fn to_i64(source: &dyn Reflect) -> Result<i64, String> {
    if let Some(v) = source.reflect_scalar_i64() {
        return Ok(v);
    }
    if let Some(v) = source.reflect_scalar_f64() {
        return Ok(v as i64);
    }
    if let Some(b) = source.reflect_scalar_bool() {
        return Ok(if b { 1 } else { 0 });
    }
    if let Some(s) = source.reflect_scalar_string() {
        return s
            .parse::<i64>()
            .map_err(|_| format!("cannot parse '{s}' as i64"));
    }
    Err(format!(
        "unsupported source type '{}' for i64 conversion",
        source.reflect_type_name()
    ))
}

/// Source as u64 (port of convertToUint).
fn to_u64(source: &dyn Reflect) -> Result<u64, String> {
    let i = to_i64(source)?;
    u64::try_from(i).map_err(|_| format!("{i} is negative for u64 conversion"))
}

/// Source as f64 (port of convertToFloat).
fn to_f64(source: &dyn Reflect) -> Result<f64, String> {
    if let Some(v) = source.reflect_scalar_f64() {
        return Ok(v);
    }
    if let Some(b) = source.reflect_scalar_bool() {
        return Ok(if b { 1.0 } else { 0.0 });
    }
    if let Some(s) = source.reflect_scalar_string() {
        return s
            .parse::<f64>()
            .map_err(|_| format!("cannot parse '{s}' as f64"));
    }
    Err(format!(
        "unsupported source type '{}' for f64 conversion",
        source.reflect_type_name()
    ))
}

/// Source as bool (port of convertToBool): bool, numbers (!= 0), strings.
fn to_bool(source: &dyn Reflect) -> Result<bool, String> {
    if let Some(b) = source.reflect_scalar_bool() {
        return Ok(b);
    }
    if let Some(v) = source.reflect_scalar_f64() {
        return Ok(v != 0.0);
    }
    if let Some(s) = source.reflect_scalar_string() {
        return s
            .parse::<bool>()
            .map_err(|_| format!("cannot parse '{s}' as bool"));
    }
    Err(format!(
        "unsupported source type '{}' for bool conversion",
        source.reflect_type_name()
    ))
}

/// Source as String (port of convertToString): any scalar renders directly.
fn to_string(source: &dyn Reflect) -> Result<String, String> {
    if let Some(s) = source.reflect_scalar_string() {
        return Ok(s);
    }
    if let Some(v) = source.reflect_scalar_f64() {
        return Ok(v.to_string());
    }
    if let Some(b) = source.reflect_scalar_bool() {
        return Ok(b.to_string());
    }
    Err(format!(
        "unsupported source type '{}' for string conversion",
        source.reflect_type_name()
    ))
}

/// Source as a lossless json Number, when it is numeric or numeric-string.
fn to_number(source: &dyn Reflect) -> Option<Number> {
    if let Some(i) = source.reflect_scalar_i64() {
        return Some(if i < 0 {
            Number::NegInt(i)
        } else {
            Number::PosInt(i as u64)
        });
    }
    if let Some(f) = source.reflect_scalar_f64() {
        return Some(Number::Float(f));
    }
    if let Some(s) = source.reflect_scalar_string() {
        if let Ok(i) = s.parse::<i64>() {
            return Some(if i < 0 {
                Number::NegInt(i)
            } else {
                Number::PosInt(i as u64)
            });
        }
        return s.parse::<f64>().ok().map(Number::Float);
    }
    None
}
