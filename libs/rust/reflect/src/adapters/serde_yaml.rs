//! Serde adapter (feature `serde-yaml`): `impl Reflect` for `serde_yaml::Value`
//! and its `Number` / `Mapping` / `TaggedValue` parts, so serde-parsed YAML
//! participates in the reflection engine exactly like `serde_json::Value`
//! (feature `serde-json`). This is the only file in the crate that imports
//! `serde_yaml` (ADR 0002).
//!
//! `serde_yaml::Value` is an enum (`Null/Bool/Number/String/Sequence/Mapping/
//! Tagged`), so it gets the full `ReflectEnum` shape; instances route by
//! variant for map/sequence/scalar access. A `Tagged` value routes as its
//! inner value.

use std::any::{Any, TypeId, type_name};

use serde_yaml::value::TaggedValue;
use serde_yaml::{Mapping, Number, Value};

use super::{into_t, unsupported};
use crate::domain::{
    Reflect, ReflectEnum, ReflectKind, ReflectMap, ReflectNew, ReflectRef, ReflectRefMut,
    ReflectSequence, TypeInfo, VariantInfo, register_type_info, type_info,
};
use crate::error::ReflectError;

impl Reflect for Value {
    fn reflect_type_name(&self) -> &'static str {
        match self {
            Value::Null => "null",
            Value::Bool(_) => "boolean",
            Value::Number(_) => "number",
            Value::String(_) => "string",
            Value::Sequence(_) => "array",
            Value::Mapping(_) => "object",
            Value::Tagged(tagged) => tagged.value.reflect_type_name(),
        }
    }

    fn reflect_stable_string(&self) -> String {
        crate::application::stable_string(self)
    }

    fn reflect_ref(&self) -> ReflectRef<'_> {
        match self {
            Value::Mapping(_) => ReflectRef::Map(self),
            Value::Sequence(_) => ReflectRef::Sequence(self),
            Value::Tagged(tagged) => tagged.value.reflect_ref(),
            _ => ReflectRef::Scalar(self),
        }
    }

    fn reflect_ref_mut(&mut self) -> ReflectRefMut<'_> {
        match self {
            Value::Mapping(_) => ReflectRefMut::Map(self),
            Value::Sequence(_) => ReflectRefMut::Sequence(self),
            Value::Tagged(tagged) => tagged.value.reflect_ref_mut(),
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
        // carry the Null constructor so TypeInfo::construct() works (the
        // zero of a YAML value is Null — used by manipulation's set)
        register_type_info(TypeId::of::<Value>(), TypeInfo::of_constructible::<Value>)
    }

    fn reflect_zero(&self) -> Option<Box<dyn Reflect>> {
        Some(<Value as ReflectNew>::reflect_new())
    }

    fn reflect_scalar_i64(&self) -> Option<i64> {
        match self {
            Value::Number(n) => n
                .as_i64()
                .or_else(|| n.as_u64().and_then(|v| i64::try_from(v).ok())),
            _ => None,
        }
    }

    fn reflect_scalar_f64(&self) -> Option<f64> {
        match self {
            Value::Number(n) => n.as_f64(),
            _ => None,
        }
    }

    fn reflect_scalar_bool(&self) -> Option<bool> {
        match self {
            Value::Bool(b) => Some(*b),
            _ => None,
        }
    }

    fn reflect_scalar_string(&self) -> Option<String> {
        match self {
            Value::Null => Some("null".to_string()),
            Value::Bool(b) => Some(b.to_string()),
            Value::Number(n) => Some(n.to_string()),
            Value::String(s) => Some(s.clone()),
            Value::Tagged(tagged) => tagged.value.reflect_scalar_string(),
            _ => None,
        }
    }
}

impl ReflectNew for Value {
    fn reflect_new() -> Box<dyn Reflect> {
        Box::new(Value::Null)
    }
}

/// Extract a string key from an erased reflected key (`String` or a
/// `serde_yaml::Value::String`).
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
        match self {
            Value::Mapping(mapping) => key_as_str(key)
                .and_then(|k| mapping.get(Value::String(k.to_string())))
                .map(|value| value as &dyn Reflect),
            Value::Tagged(tagged) => ReflectMap::reflect_get(&tagged.value, key),
            _ => None,
        }
    }

    fn reflect_get_mut(&mut self, key: &dyn Reflect) -> Option<&mut dyn Reflect> {
        match self {
            Value::Mapping(mapping) => key_as_str(key)
                .and_then(|k| mapping.get_mut(Value::String(k.to_string())))
                .map(|value| value as &mut dyn Reflect),
            Value::Tagged(tagged) => ReflectMap::reflect_get_mut(&mut tagged.value, key),
            _ => None,
        }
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
            Value::Mapping(mapping) => {
                mapping.insert(Value::String(key), value);
                Ok(())
            }
            Value::Tagged(tagged) => ReflectMap::reflect_set_key(
                &mut tagged.value,
                &box_reflect_string(key),
                box_reflect_value(value),
            ),
            _ => Err(unsupported("reflect_set_key", &type_name)),
        }
    }

    fn reflect_delete_key(&mut self, key: &dyn Reflect) -> Result<(), ReflectError> {
        let type_name = self.reflect_type_name().to_string();
        let key = key_as_str(key)
            .ok_or_else(|| unsupported("reflect_delete_key (non-string key)", &type_name))?
            .to_string();
        match self {
            Value::Mapping(mapping) => match mapping.remove(Value::String(key.clone())) {
                Some(_) => Ok(()),
                None => Err(ReflectError::KeyNotFound { key, type_name }),
            },
            Value::Tagged(tagged) => {
                ReflectMap::reflect_delete_key(&mut tagged.value, &box_reflect_string(key))
            }
            _ => Err(unsupported("reflect_delete_key", &type_name)),
        }
    }

    fn reflect_iter<'a>(
        &'a self,
    ) -> Box<dyn Iterator<Item = (&'a dyn Reflect, &'a dyn Reflect)> + 'a> {
        match self {
            Value::Mapping(mapping) => Box::new(
                mapping
                    .iter()
                    .map(|(k, v)| (k as &dyn Reflect, v as &dyn Reflect)),
            ),
            Value::Tagged(tagged) => ReflectMap::reflect_iter(&tagged.value),
            _ => Box::new(std::iter::empty()),
        }
    }

    fn reflect_length(&self) -> usize {
        match self {
            Value::Mapping(mapping) => mapping.len(),
            Value::Tagged(tagged) => ReflectMap::reflect_length(&tagged.value),
            _ => 0,
        }
    }

    fn reflect_key_type_info(&self) -> &'static TypeInfo {
        type_info::<Value>()
    }

    fn reflect_value_type_info(&self) -> &'static TypeInfo {
        type_info::<Value>()
    }
}

fn box_reflect_string(s: String) -> Box<dyn Reflect> {
    Box::new(s)
}

fn box_reflect_value(v: Value) -> Box<dyn Reflect> {
    Box::new(v)
}

impl ReflectSequence for Value {
    fn reflect_get(&self, index: usize) -> Option<&dyn Reflect> {
        match self {
            Value::Sequence(seq) => seq.get(index).map(|value| value as &dyn Reflect),
            Value::Tagged(tagged) => ReflectSequence::reflect_get(&tagged.value, index),
            _ => None,
        }
    }

    fn reflect_length(&self) -> usize {
        match self {
            Value::Sequence(seq) => seq.len(),
            Value::Tagged(tagged) => ReflectMap::reflect_length(&tagged.value),
            _ => 0,
        }
    }

    fn reflect_set_index(
        &mut self,
        index: usize,
        value: Box<dyn Reflect>,
    ) -> Result<(), ReflectError> {
        let value = into_t::<Value>(value)?;
        match self {
            Value::Sequence(seq) => {
                if index >= seq.len() {
                    return Err(ReflectError::IndexOutOfBounds {
                        index,
                        length: seq.len(),
                        type_name: type_name::<Self>().to_string(),
                    });
                }
                seq[index] = value;
                Ok(())
            }
            Value::Tagged(tagged) => ReflectSequence::reflect_set_index(
                &mut tagged.value,
                index,
                box_reflect_value(value),
            ),
            _ => Err(unsupported("reflect_set_index", self.reflect_type_name())),
        }
    }

    fn reflect_push(&mut self, value: Box<dyn Reflect>) -> Result<(), ReflectError> {
        let value = into_t::<Value>(value)?;
        match self {
            Value::Sequence(seq) => {
                seq.push(value);
                Ok(())
            }
            Value::Tagged(tagged) => {
                ReflectSequence::reflect_push(&mut tagged.value, box_reflect_value(value))
            }
            _ => Err(unsupported("reflect_push", self.reflect_type_name())),
        }
    }

    fn reflect_delete_index(&mut self, index: usize) -> Result<(), ReflectError> {
        match self {
            Value::Sequence(seq) => {
                if index >= seq.len() {
                    return Err(ReflectError::IndexOutOfBounds {
                        index,
                        length: seq.len(),
                        type_name: type_name::<Self>().to_string(),
                    });
                }
                seq.remove(index);
                Ok(())
            }
            Value::Tagged(tagged) => {
                ReflectSequence::reflect_delete_index(&mut tagged.value, index)
            }
            _ => Err(unsupported(
                "reflect_delete_index",
                self.reflect_type_name(),
            )),
        }
    }

    fn reflect_iter<'a>(&'a self) -> Box<dyn Iterator<Item = &'a dyn Reflect> + 'a> {
        match self {
            Value::Sequence(seq) => Box::new(seq.iter().map(|value| value as &dyn Reflect)),
            Value::Tagged(tagged) => ReflectSequence::reflect_iter(&tagged.value),
            _ => Box::new(std::iter::empty()),
        }
    }

    fn reflect_element_type_info(&self) -> &'static TypeInfo {
        type_info::<Value>()
    }
}

impl ReflectEnum for Value {
    fn reflect_active_variant(&self) -> &'static str {
        match self {
            Value::Null => "Null",
            Value::Bool(_) => "Bool",
            Value::Number(_) => "Number",
            Value::String(_) => "String",
            Value::Sequence(_) => "Sequence",
            Value::Mapping(_) => "Mapping",
            Value::Tagged(_) => "Tagged",
        }
    }

    fn reflect_variants(&self) -> &'static [VariantInfo] {
        static VARIANTS: std::sync::OnceLock<Vec<VariantInfo>> = std::sync::OnceLock::new();
        VARIANTS
            .get_or_init(|| {
                vec![
                    VariantInfo {
                        name: "Null",
                        payload_type_info: None,
                    },
                    VariantInfo {
                        name: "Bool",
                        payload_type_info: Some(type_info::<bool>()),
                    },
                    VariantInfo {
                        name: "Number",
                        payload_type_info: Some(type_info::<Number>()),
                    },
                    VariantInfo {
                        name: "String",
                        payload_type_info: Some(type_info::<String>()),
                    },
                    VariantInfo {
                        name: "Sequence",
                        payload_type_info: Some(type_info::<Vec<Value>>()),
                    },
                    VariantInfo {
                        name: "Mapping",
                        payload_type_info: Some(type_info::<Mapping>()),
                    },
                    VariantInfo {
                        name: "Tagged",
                        payload_type_info: Some(type_info::<Box<TaggedValue>>()),
                    },
                ]
            })
            .as_slice()
    }

    fn reflect_active_variant_payload(&self) -> Option<&dyn Reflect> {
        match self {
            Value::Null => None,
            Value::Bool(value) => Some(value as &dyn Reflect),
            Value::Number(value) => Some(value as &dyn Reflect),
            Value::String(value) => Some(value as &dyn Reflect),
            Value::Sequence(value) => Some(value as &dyn Reflect),
            Value::Mapping(value) => Some(value as &dyn Reflect),
            Value::Tagged(value) => Some(value as &dyn Reflect),
        }
    }

    fn reflect_active_variant_payload_mut(&mut self) -> Option<&mut dyn Reflect> {
        match self {
            Value::Null => None,
            Value::Bool(value) => Some(value as &mut dyn Reflect),
            Value::Number(value) => Some(value as &mut dyn Reflect),
            Value::String(value) => Some(value as &mut dyn Reflect),
            Value::Sequence(value) => Some(value as &mut dyn Reflect),
            Value::Mapping(value) => Some(value as &mut dyn Reflect),
            Value::Tagged(value) => Some(value as &mut dyn Reflect),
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
        match variant_name {
            "Null" => {
                if payload.is_some() {
                    return Err(mismatch("unit variant takes no payload".to_string()));
                }
                *self = Value::Null;
                Ok(())
            }
            "Bool" => {
                *self = Value::Bool(
                    *payload
                        .ok_or_else(|| missing("Bool"))?
                        .reflect_into_any()
                        .downcast::<bool>()
                        .map_err(|_| mismatch("payload type mismatch".to_string()))?,
                );
                Ok(())
            }
            "Number" => {
                *self = Value::Number(
                    *payload
                        .ok_or_else(|| missing("Number"))?
                        .reflect_into_any()
                        .downcast::<Number>()
                        .map_err(|_| mismatch("payload type mismatch".to_string()))?,
                );
                Ok(())
            }
            "String" => {
                *self = Value::String(
                    *payload
                        .ok_or_else(|| missing("String"))?
                        .reflect_into_any()
                        .downcast::<String>()
                        .map_err(|_| mismatch("payload type mismatch".to_string()))?,
                );
                Ok(())
            }
            "Sequence" => {
                *self = Value::Sequence(
                    *payload
                        .ok_or_else(|| missing("Sequence"))?
                        .reflect_into_any()
                        .downcast::<Vec<Value>>()
                        .map_err(|_| mismatch("payload type mismatch".to_string()))?,
                );
                Ok(())
            }
            "Mapping" => {
                *self = Value::Mapping(
                    *payload
                        .ok_or_else(|| missing("Mapping"))?
                        .reflect_into_any()
                        .downcast::<Mapping>()
                        .map_err(|_| mismatch("payload type mismatch".to_string()))?,
                );
                Ok(())
            }
            "Tagged" => {
                let boxed: Box<TaggedValue> = *payload
                    .ok_or_else(|| missing("Tagged"))?
                    .reflect_into_any()
                    .downcast::<Box<TaggedValue>>()
                    .map_err(|_| mismatch("payload type mismatch".to_string()))?;
                *self = Value::Tagged(boxed);
                Ok(())
            }
            other => Err(ReflectError::UnknownVariant {
                variant: other.to_string(),
                type_name: type_name::<Value>().to_string(),
            }),
        }
    }
}

/// `serde_yaml::Number` is a final scalar value (int/uint/float), not a shape
/// to dive into.
impl Reflect for Number {
    fn reflect_type_name(&self) -> &'static str {
        "number"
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
        Box::new(self.clone())
    }

    fn reflect_apply(&mut self, value: &dyn Reflect) -> Result<(), ReflectError> {
        let source = value
            .reflect_as_any()
            .downcast_ref::<Number>()
            .ok_or_else(|| ReflectError::ShapeMismatch {
                operation: "reflect_apply",
                target: type_name::<Number>().to_string(),
                source: value.reflect_type_name().to_string(),
            })?;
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
        ReflectKind::Scalar
    }

    fn reflect_scalar_i64(&self) -> Option<i64> {
        self.as_i64()
            .or_else(|| self.as_u64().and_then(|v| i64::try_from(v).ok()))
    }

    fn reflect_scalar_f64(&self) -> Option<f64> {
        self.as_f64()
    }

    fn reflect_scalar_string(&self) -> Option<String> {
        Some(self.to_string())
    }
}

/// `serde_yaml::Mapping` is the mapping payload type; it routes as a map
/// itself (keys are `Value`s, usually strings).
impl Reflect for Mapping {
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
            .downcast_ref::<Mapping>()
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

impl ReflectMap for Mapping {
    fn reflect_get(&self, key: &dyn Reflect) -> Option<&dyn Reflect> {
        key_as_str(key)
            .and_then(|k| self.get(Value::String(k.to_string())))
            .map(|value| value as &dyn Reflect)
    }

    fn reflect_get_mut(&mut self, key: &dyn Reflect) -> Option<&mut dyn Reflect> {
        key_as_str(key)
            .and_then(|k| self.get_mut(Value::String(k.to_string())))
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
        self.insert(Value::String(key), into_t::<Value>(value)?);
        Ok(())
    }

    fn reflect_delete_key(&mut self, key: &dyn Reflect) -> Result<(), ReflectError> {
        let key = key_as_str(key)
            .ok_or_else(|| unsupported("reflect_delete_key (non-string key)", type_name::<Self>()))?
            .to_string();
        match self.remove(Value::String(key.clone())) {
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
        type_info::<Value>()
    }

    fn reflect_value_type_info(&self) -> &'static TypeInfo {
        type_info::<Value>()
    }
}

/// `serde_yaml::TaggedValue` (`!Tag` payload): routes as its inner value.
impl Reflect for TaggedValue {
    fn reflect_type_name(&self) -> &'static str {
        self.value.reflect_type_name()
    }

    fn reflect_stable_string(&self) -> String {
        format!("!{} {}", self.tag, self.value.reflect_stable_string())
    }

    fn reflect_ref(&self) -> ReflectRef<'_> {
        self.value.reflect_ref()
    }

    fn reflect_ref_mut(&mut self) -> ReflectRefMut<'_> {
        self.value.reflect_ref_mut()
    }

    fn reflect_clone(&self) -> Box<dyn Reflect> {
        Box::new(self.clone())
    }

    fn reflect_apply(&mut self, value: &dyn Reflect) -> Result<(), ReflectError> {
        let source = value
            .reflect_as_any()
            .downcast_ref::<TaggedValue>()
            .ok_or_else(|| ReflectError::ShapeMismatch {
                operation: "reflect_apply",
                target: type_name::<TaggedValue>().to_string(),
                source: value.reflect_type_name().to_string(),
            })?;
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
        ReflectKind::Enum
    }

    fn reflect_scalar_string(&self) -> Option<String> {
        self.value.reflect_scalar_string()
    }
}
