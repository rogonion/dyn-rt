//! Serde adapter (feature `serde-toml`): `impl Reflect` for `toml::Value` and
//! its `Datetime` / `Table` parts, so serde-parsed TOML participates in the
//! reflection engine exactly like `serde_json::Value` (feature `serde-json`).
//! This is the only file in the crate that imports `toml` (ADR 0002).
//!
//! `toml::Value` is an enum (`String/Integer/Float/Boolean/Datetime/Array/
//! Table`) — TOML has no null, so the zero value is an EMPTY TABLE (used by
//! `TypeInfo::construct()`, e.g. manipulation's `set` on a missing key).
//! Instances route by variant for map/sequence/scalar access.

use std::any::{Any, TypeId, type_name};

use toml::value::{Array, Datetime, Table, Value};

use super::{into_t, unsupported};
use crate::domain::{
    Reflect, ReflectEnum, ReflectKind, ReflectMap, ReflectNew, ReflectRef, ReflectRefMut,
    ReflectSequence, TypeInfo, VariantInfo, register_type_info, type_info,
};
use crate::error::ReflectError;

impl Reflect for Value {
    fn reflect_type_name(&self) -> &'static str {
        match self {
            Value::String(_) => "string",
            Value::Integer(_) => "integer",
            Value::Float(_) => "float",
            Value::Boolean(_) => "boolean",
            Value::Datetime(_) => "datetime",
            Value::Array(_) => "array",
            Value::Table(_) => "table",
        }
    }

    fn reflect_stable_string(&self) -> String {
        crate::application::stable_string(self)
    }

    fn reflect_ref(&self) -> ReflectRef<'_> {
        match self {
            Value::Table(_) => ReflectRef::Map(self),
            Value::Array(_) => ReflectRef::Sequence(self),
            _ => ReflectRef::Scalar(self),
        }
    }

    fn reflect_ref_mut(&mut self) -> ReflectRefMut<'_> {
        match self {
            Value::Table(_) => ReflectRefMut::Map(self),
            Value::Array(_) => ReflectRefMut::Sequence(self),
            _ => ReflectRefMut::Scalar(self),
        }
    }

    fn reflect_clone(&self) -> Box<dyn Reflect> {
        Box::new(self.clone())
    }

    fn reflect_apply(&mut self, value: &dyn Reflect) -> Result<(), ReflectError> {
        if value.reflect_as_any().type_id() != TypeId::of::<Value>() {
            return Err(ReflectError::ShapeMismatch {
                operation: "reflect_apply",
                target: type_name::<Value>().to_string(),
                source: value.reflect_type_name().to_string(),
            });
        }
        let source = value
            .reflect_as_any()
            .downcast_ref::<Value>()
            .expect("type id checked");
        *self = source.clone();
        Ok(())
    }

    fn reflect_as_any(&self) -> &dyn Any {
        self
    }

    fn reflect_as_any_mut(&mut self) -> &mut dyn Any {
        self
    }

    fn reflect_into_any(self: Box<Self>) -> Box<dyn Any> {
        self
    }

    fn reflect_kind() -> ReflectKind {
        // Nominal enum at the type level; instances route by variant.
        ReflectKind::Enum
    }

    fn reflect_type_info() -> &'static TypeInfo {
        // carry the empty-table constructor so TypeInfo::construct() works
        // (TOML has no null; the zero of a TOML value is an empty table)
        register_type_info(TypeId::of::<Value>(), TypeInfo::of_constructible::<Value>)
    }

    fn reflect_zero(&self) -> Option<Box<dyn Reflect>> {
        Some(<Value as ReflectNew>::reflect_new())
    }

    fn reflect_scalar_i64(&self) -> Option<i64> {
        match self {
            Value::Integer(i) => Some(*i),
            _ => None,
        }
    }

    fn reflect_scalar_f64(&self) -> Option<f64> {
        match self {
            Value::Integer(i) => Some(*i as f64),
            Value::Float(f) => Some(*f),
            _ => None,
        }
    }

    fn reflect_scalar_bool(&self) -> Option<bool> {
        match self {
            Value::Boolean(b) => Some(*b),
            _ => None,
        }
    }

    fn reflect_scalar_string(&self) -> Option<String> {
        match self {
            Value::String(s) => Some(s.clone()),
            Value::Integer(i) => Some(i.to_string()),
            Value::Float(f) => Some(f.to_string()),
            Value::Boolean(b) => Some(b.to_string()),
            Value::Datetime(d) => Some(d.to_string()),
            _ => None,
        }
    }
}

impl ReflectNew for Value {
    fn reflect_new() -> Box<dyn Reflect> {
        Box::new(Value::Table(Table::new()))
    }
}

/// Extract a string key from an erased reflected key (`String` or a
/// `toml::Value::String`).
fn key_as_str(key: &dyn Reflect) -> Option<&str> {
    if let Some(string) = key.reflect_as_any().downcast_ref::<String>() {
        return Some(string);
    }
    if let Some(boxed) = key.reflect_as_any().downcast_ref::<Box<String>>() {
        return Some(boxed.as_str());
    }
    if let Some(Value::String(string)) = key.reflect_as_any().downcast_ref::<Value>() {
        return Some(string);
    }
    None
}

impl ReflectMap for Value {
    fn reflect_get(&self, key: &dyn Reflect) -> Option<&dyn Reflect> {
        self.as_table()
            .and_then(|table| key_as_str(key).and_then(|k| table.get(k)))
            .map(|value| value as &dyn Reflect)
    }

    fn reflect_get_mut(&mut self, key: &dyn Reflect) -> Option<&mut dyn Reflect> {
        match self {
            Value::Table(table) => key_as_str(key).and_then(|k| table.get_mut(k)),
            _ => None,
        }
        .map(|value| value as &mut dyn Reflect)
    }

    fn reflect_set_key(
        &mut self,
        key: &dyn Reflect,
        value: Box<dyn Reflect>,
    ) -> Result<(), ReflectError> {
        let type_name = self.reflect_type_name().to_string();
        let key = key_as_str(key)
            .ok_or_else(|| unsupported("reflect_set_key (non-string key)", &type_name))?
            .to_string();
        let value = into_t::<Value>(value)?;
        match self {
            Value::Table(table) => {
                table.insert(key, value);
                Ok(())
            }
            _ => Err(unsupported("reflect_set_key", &type_name)),
        }
    }

    fn reflect_delete_key(&mut self, key: &dyn Reflect) -> Result<(), ReflectError> {
        let type_name = self.reflect_type_name().to_string();
        let key = key_as_str(key)
            .ok_or_else(|| unsupported("reflect_delete_key (non-string key)", &type_name))?
            .to_string();
        match self {
            Value::Table(table) => match table.remove(&key) {
                Some(_) => Ok(()),
                None => Err(ReflectError::KeyNotFound { key, type_name }),
            },
            _ => Err(unsupported("reflect_delete_key", &type_name)),
        }
    }

    fn reflect_iter<'a>(
        &'a self,
    ) -> Box<dyn Iterator<Item = (&'a dyn Reflect, &'a dyn Reflect)> + 'a> {
        match self.as_table() {
            Some(table) => Box::new(
                table
                    .iter()
                    .map(|(k, v)| (k as &dyn Reflect, v as &dyn Reflect)),
            ),
            None => Box::new(std::iter::empty()),
        }
    }

    fn reflect_length(&self) -> usize {
        self.as_table().map_or(0, |table| table.len())
    }

    fn reflect_key_type_info(&self) -> &'static TypeInfo {
        type_info::<String>()
    }

    fn reflect_value_type_info(&self) -> &'static TypeInfo {
        type_info::<Value>()
    }
}

impl ReflectSequence for Value {
    fn reflect_get(&self, index: usize) -> Option<&dyn Reflect> {
        self.as_array()
            .and_then(|array| array.get(index))
            .map(|value| value as &dyn Reflect)
    }

    fn reflect_length(&self) -> usize {
        self.as_array().map_or(0, |array| array.len())
    }

    fn reflect_set_index(
        &mut self,
        index: usize,
        value: Box<dyn Reflect>,
    ) -> Result<(), ReflectError> {
        let value = into_t::<Value>(value)?;
        match self {
            Value::Array(array) => {
                if index >= array.len() {
                    return Err(ReflectError::IndexOutOfBounds {
                        index,
                        length: array.len(),
                        type_name: type_name::<Self>().to_string(),
                    });
                }
                array[index] = value;
                Ok(())
            }
            _ => Err(unsupported("reflect_set_index", self.reflect_type_name())),
        }
    }

    fn reflect_push(&mut self, value: Box<dyn Reflect>) -> Result<(), ReflectError> {
        let value = into_t::<Value>(value)?;
        match self {
            Value::Array(array) => {
                array.push(value);
                Ok(())
            }
            _ => Err(unsupported("reflect_push", self.reflect_type_name())),
        }
    }

    fn reflect_delete_index(&mut self, index: usize) -> Result<(), ReflectError> {
        match self {
            Value::Array(array) => {
                if index >= array.len() {
                    return Err(ReflectError::IndexOutOfBounds {
                        index,
                        length: array.len(),
                        type_name: type_name::<Self>().to_string(),
                    });
                }
                array.remove(index);
                Ok(())
            }
            _ => Err(unsupported(
                "reflect_delete_index",
                self.reflect_type_name(),
            )),
        }
    }

    fn reflect_iter<'a>(&'a self) -> Box<dyn Iterator<Item = &'a dyn Reflect> + 'a> {
        match self.as_array() {
            Some(array) => Box::new(array.iter().map(|value| value as &dyn Reflect)),
            None => Box::new(std::iter::empty()),
        }
    }

    fn reflect_element_type_info(&self) -> &'static TypeInfo {
        type_info::<Value>()
    }
}

impl ReflectEnum for Value {
    fn reflect_active_variant(&self) -> &'static str {
        match self {
            Value::String(_) => "String",
            Value::Integer(_) => "Integer",
            Value::Float(_) => "Float",
            Value::Boolean(_) => "Boolean",
            Value::Datetime(_) => "Datetime",
            Value::Array(_) => "Array",
            Value::Table(_) => "Table",
        }
    }

    fn reflect_variants(&self) -> &'static [VariantInfo] {
        static VARIANTS: std::sync::OnceLock<Vec<VariantInfo>> = std::sync::OnceLock::new();
        VARIANTS
            .get_or_init(|| {
                vec![
                    VariantInfo {
                        name: "String",
                        payload_type_info: Some(type_info::<String>()),
                    },
                    VariantInfo {
                        name: "Integer",
                        payload_type_info: Some(type_info::<i64>()),
                    },
                    VariantInfo {
                        name: "Float",
                        payload_type_info: Some(type_info::<f64>()),
                    },
                    VariantInfo {
                        name: "Boolean",
                        payload_type_info: Some(type_info::<bool>()),
                    },
                    VariantInfo {
                        name: "Datetime",
                        payload_type_info: Some(type_info::<Datetime>()),
                    },
                    VariantInfo {
                        name: "Array",
                        payload_type_info: Some(type_info::<Array>()),
                    },
                    VariantInfo {
                        name: "Table",
                        payload_type_info: Some(type_info::<Table>()),
                    },
                ]
            })
            .as_slice()
    }

    fn reflect_active_variant_payload(&self) -> Option<&dyn Reflect> {
        match self {
            Value::String(value) => Some(value as &dyn Reflect),
            Value::Integer(value) => Some(value as &dyn Reflect),
            Value::Float(value) => Some(value as &dyn Reflect),
            Value::Boolean(value) => Some(value as &dyn Reflect),
            Value::Datetime(value) => Some(value as &dyn Reflect),
            Value::Array(value) => Some(value as &dyn Reflect),
            Value::Table(value) => Some(value as &dyn Reflect),
        }
    }

    fn reflect_active_variant_payload_mut(&mut self) -> Option<&mut dyn Reflect> {
        match self {
            Value::String(value) => Some(value as &mut dyn Reflect),
            Value::Integer(value) => Some(value as &mut dyn Reflect),
            Value::Float(value) => Some(value as &mut dyn Reflect),
            Value::Boolean(value) => Some(value as &mut dyn Reflect),
            Value::Datetime(value) => Some(value as &mut dyn Reflect),
            Value::Array(value) => Some(value as &mut dyn Reflect),
            Value::Table(value) => Some(value as &mut dyn Reflect),
        }
    }

    fn reflect_set_variant(
        &mut self,
        variant_name: &str,
        payload: Option<Box<dyn Reflect>>,
    ) -> Result<(), ReflectError> {
        let mismatch = |source: String| ReflectError::ShapeMismatch {
            operation: "reflect_set_variant",
            target: type_name::<Value>().to_string(),
            source,
        };
        let missing = |variant: &str| ReflectError::UnknownVariant {
            variant: format!("{variant} (missing payload)"),
            type_name: type_name::<Value>().to_string(),
        };
        let payload = |variant: &str| payload.ok_or_else(|| missing(variant));
        match variant_name {
            "String" => {
                *self = Value::String(
                    *payload("String")?
                        .reflect_into_any()
                        .downcast::<String>()
                        .map_err(|_| mismatch("payload type mismatch".to_string()))?,
                );
                Ok(())
            }
            "Integer" => {
                *self = Value::Integer(
                    *payload("Integer")?
                        .reflect_into_any()
                        .downcast::<i64>()
                        .map_err(|_| mismatch("payload type mismatch".to_string()))?,
                );
                Ok(())
            }
            "Float" => {
                *self = Value::Float(
                    *payload("Float")?
                        .reflect_into_any()
                        .downcast::<f64>()
                        .map_err(|_| mismatch("payload type mismatch".to_string()))?,
                );
                Ok(())
            }
            "Boolean" => {
                *self = Value::Boolean(
                    *payload("Boolean")?
                        .reflect_into_any()
                        .downcast::<bool>()
                        .map_err(|_| mismatch("payload type mismatch".to_string()))?,
                );
                Ok(())
            }
            "Datetime" => {
                *self = Value::Datetime(
                    *payload("Datetime")?
                        .reflect_into_any()
                        .downcast::<Datetime>()
                        .map_err(|_| mismatch("payload type mismatch".to_string()))?,
                );
                Ok(())
            }
            "Array" => {
                *self = Value::Array(
                    *payload("Array")?
                        .reflect_into_any()
                        .downcast::<Array>()
                        .map_err(|_| mismatch("payload type mismatch".to_string()))?,
                );
                Ok(())
            }
            "Table" => {
                *self = Value::Table(
                    *payload("Table")?
                        .reflect_into_any()
                        .downcast::<Table>()
                        .map_err(|_| mismatch("payload type mismatch".to_string()))?,
                );
                Ok(())
            }
            other => Err(ReflectError::UnknownVariant {
                variant: other.to_string(),
                type_name: type_name::<Value>().to_string(),
            }),
        }
    }
}

/// `toml::Datetime` is a final scalar value (rendered via its `Display`).
impl Reflect for Datetime {
    fn reflect_type_name(&self) -> &'static str {
        "datetime"
    }

    fn reflect_stable_string(&self) -> String {
        crate::application::stable_string(self)
    }

    fn reflect_ref(&self) -> ReflectRef<'_> {
        ReflectRef::Scalar(self)
    }

    fn reflect_ref_mut(&mut self) -> ReflectRefMut<'_> {
        ReflectRefMut::Scalar(self)
    }

    fn reflect_clone(&self) -> Box<dyn Reflect> {
        Box::new(*self)
    }

    fn reflect_apply(&mut self, value: &dyn Reflect) -> Result<(), ReflectError> {
        let source = value
            .reflect_as_any()
            .downcast_ref::<Datetime>()
            .ok_or_else(|| ReflectError::ShapeMismatch {
                operation: "reflect_apply",
                target: type_name::<Datetime>().to_string(),
                source: value.reflect_type_name().to_string(),
            })?;
        *self = *source;
        Ok(())
    }

    fn reflect_as_any(&self) -> &dyn Any {
        self
    }

    fn reflect_as_any_mut(&mut self) -> &mut dyn Any {
        self
    }

    fn reflect_into_any(self: Box<Self>) -> Box<dyn Any> {
        self
    }

    fn reflect_kind() -> ReflectKind {
        ReflectKind::Scalar
    }

    fn reflect_scalar_string(&self) -> Option<String> {
        Some(self.to_string())
    }
}

/// `toml::Table` (`Map<String, Value>`) is the table payload type; it routes
/// as a map itself.
impl Reflect for Table {
    fn reflect_type_name(&self) -> &'static str {
        type_name::<Self>()
    }

    fn reflect_stable_string(&self) -> String {
        crate::application::stable_string(self)
    }

    fn reflect_ref(&self) -> ReflectRef<'_> {
        ReflectRef::Map(self)
    }

    fn reflect_ref_mut(&mut self) -> ReflectRefMut<'_> {
        ReflectRefMut::Map(self)
    }

    fn reflect_clone(&self) -> Box<dyn Reflect> {
        Box::new(self.clone())
    }

    fn reflect_apply(&mut self, value: &dyn Reflect) -> Result<(), ReflectError> {
        if value.reflect_as_any().type_id() != TypeId::of::<Self>() {
            return Err(ReflectError::ShapeMismatch {
                operation: "reflect_apply",
                target: type_name::<Self>().to_string(),
                source: value.reflect_type_name().to_string(),
            });
        }
        let source = value
            .reflect_as_any()
            .downcast_ref::<Table>()
            .expect("type id checked");
        *self = source.clone();
        Ok(())
    }

    fn reflect_as_any(&self) -> &dyn Any {
        self
    }

    fn reflect_as_any_mut(&mut self) -> &mut dyn Any {
        self
    }

    fn reflect_into_any(self: Box<Self>) -> Box<dyn Any> {
        self
    }

    fn reflect_kind() -> ReflectKind {
        ReflectKind::Map
    }
}

impl ReflectMap for Table {
    fn reflect_get(&self, key: &dyn Reflect) -> Option<&dyn Reflect> {
        key_as_str(key)
            .and_then(|k| self.get(k))
            .map(|value| value as &dyn Reflect)
    }

    fn reflect_get_mut(&mut self, key: &dyn Reflect) -> Option<&mut dyn Reflect> {
        key_as_str(key)
            .and_then(|k| self.get_mut(k))
            .map(|value| value as &mut dyn Reflect)
    }

    fn reflect_set_key(
        &mut self,
        key: &dyn Reflect,
        value: Box<dyn Reflect>,
    ) -> Result<(), ReflectError> {
        let key = key_as_str(key)
            .ok_or_else(|| unsupported("reflect_set_key (non-string key)", type_name::<Self>()))?
            .to_string();
        self.insert(key, into_t::<Value>(value)?);
        Ok(())
    }

    fn reflect_delete_key(&mut self, key: &dyn Reflect) -> Result<(), ReflectError> {
        let key = key_as_str(key)
            .ok_or_else(|| unsupported("reflect_delete_key (non-string key)", type_name::<Self>()))?
            .to_string();
        match self.remove(&key) {
            Some(_) => Ok(()),
            None => Err(ReflectError::KeyNotFound {
                key,
                type_name: type_name::<Self>().to_string(),
            }),
        }
    }

    fn reflect_iter<'a>(
        &'a self,
    ) -> Box<dyn Iterator<Item = (&'a dyn Reflect, &'a dyn Reflect)> + 'a> {
        Box::new(
            self.iter()
                .map(|(k, v)| (k as &dyn Reflect, v as &dyn Reflect)),
        )
    }

    fn reflect_length(&self) -> usize {
        self.len()
    }

    fn reflect_key_type_info(&self) -> &'static TypeInfo {
        type_info::<String>()
    }

    fn reflect_value_type_info(&self) -> &'static TypeInfo {
        type_info::<Value>()
    }
}
