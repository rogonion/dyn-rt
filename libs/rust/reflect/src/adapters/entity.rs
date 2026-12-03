//! Entities: open, insertion-ordered maps of reflected values.
//!
//! An entity is `EntityMap` — `Vec<(String, Box<dyn Reflect>)>`, insertion
//! order kept, duplicate keys replace in place (the same replace-in-place
//! rule as JSON objects). Insertion order is the defined ordering so wire
//! output is byte-identical across Rust and TS (TS objects are
//! insertion-ordered for string keys). Values are unbounded: any reflected
//! value, and any `'static + Send + Sync` payload via
//! [`super::unknown::Native`].
//!
//! `EntityMap` itself implements `Reflect` (as a map), so entities nest inside
//! other reflected structures and work with manipulation/schema. It lives in
//! adapters (not domain) precisely because it is an implementation of the
//! `Reflect`/`ReflectMap` ports — modules like notebook-runtime reuse it from
//! here (`dyn_rt_reflect::EntityMap`, `entity_map!`).

use std::any::type_name;
use std::fmt;

use crate::domain::{
    Reflect, ReflectKind, ReflectMap, ReflectRef, ReflectRefMut, TypeInfo, type_info,
};
use crate::error::ReflectError;

/// Box a concrete reflected value as a trait object.
pub fn box_reflect<T: Reflect + 'static>(value: T) -> Box<dyn Reflect> {
    Box::new(value)
}

/// An open entity: insertion-ordered string-keyed map of reflected values.
#[derive(Default)]
pub struct EntityMap(pub Vec<(String, Box<dyn Reflect>)>);

impl EntityMap {
    pub fn new() -> Self {
        EntityMap(Vec::new())
    }

    /// Insert `value` at `key`; a duplicate key replaces the value in place
    /// (order preserved).
    pub fn insert(&mut self, key: &str, value: Box<dyn Reflect>) {
        match self.0.iter_mut().find(|(k, _)| k == key) {
            Some((_, slot)) => *slot = value,
            None => self.0.push((key.to_string(), value)),
        }
    }

    pub fn get(&self, key: &str) -> Option<&dyn Reflect> {
        self.0
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.as_ref())
    }

    pub fn get_mut(&mut self, key: &str) -> Option<&mut dyn Reflect> {
        self.0
            .iter_mut()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.as_mut())
    }

    pub fn remove(&mut self, key: &str) -> Option<Box<dyn Reflect>> {
        let position = self.0.iter().position(|(k, _)| k == key)?;
        Some(self.0.remove(position).1)
    }

    pub fn contains_key(&self, key: &str) -> bool {
        self.0.iter().any(|(k, _)| k == key)
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn iter(&self) -> impl Iterator<Item = (&str, &dyn Reflect)> {
        self.0.iter().map(|(k, v)| (k.as_str(), v.as_ref()))
    }

    /// The value at `key` as a string, when it is a `String`.
    pub fn get_str(&self, key: &str) -> Option<&str> {
        self.get(key)
            .and_then(|v| v.reflect_as_any().downcast_ref::<String>())
            .map(|s| s.as_str())
    }

    /// The value at `key` as i64, when it is an integer scalar.
    pub fn get_i64(&self, key: &str) -> Option<i64> {
        self.get(key).and_then(|v| v.reflect_scalar_i64())
    }
}

impl Clone for EntityMap {
    fn clone(&self) -> Self {
        EntityMap(
            self.0
                .iter()
                .map(|(k, v)| (k.clone(), v.reflect_clone()))
                .collect(),
        )
    }
}

impl fmt::Debug for EntityMap {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_map()
            .entries(self.0.iter().map(|(k, v)| (k, v.reflect_type_name())))
            .finish()
    }
}

impl Reflect for EntityMap {
    fn reflect_type_name(&self) -> &'static str {
        "dyn_rt_notebook_runtime::EntityMap"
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
        let source = value
            .reflect_as_any()
            .downcast_ref::<EntityMap>()
            .ok_or_else(|| ReflectError::ShapeMismatch {
                operation: "reflect_apply",
                target: type_name::<EntityMap>().to_string(),
                source: value.reflect_type_name().to_string(),
            })?;
        self.0 = source
            .0
            .iter()
            .map(|(k, v)| (k.clone(), v.reflect_clone()))
            .collect();
        Ok(())
    }

    fn reflect_as_any(&self) -> &dyn std::any::Any {
        self
    }

    fn reflect_as_any_mut(&mut self) -> &mut dyn std::any::Any {
        self
    }

    fn reflect_into_any(self: Box<Self>) -> Box<dyn std::any::Any> {
        self
    }

    fn reflect_kind() -> ReflectKind {
        ReflectKind::Map
    }
}

impl ReflectMap for EntityMap {
    fn reflect_get(&self, key: &dyn Reflect) -> Option<&dyn Reflect> {
        let key = key.reflect_as_any().downcast_ref::<String>()?;
        self.get(key)
    }

    fn reflect_get_mut(&mut self, key: &dyn Reflect) -> Option<&mut dyn Reflect> {
        let key = key.reflect_as_any().downcast_ref::<String>()?;
        self.get_mut(key)
    }

    fn reflect_set_key(
        &mut self,
        key: &dyn Reflect,
        value: Box<dyn Reflect>,
    ) -> Result<(), ReflectError> {
        let key = key
            .reflect_as_any()
            .downcast_ref::<String>()
            .ok_or_else(|| ReflectError::ShapeMismatch {
                operation: "reflect_set_key",
                target: "String key".to_string(),
                source: key.reflect_type_name().to_string(),
            })?
            .clone();
        self.insert(&key, value);
        Ok(())
    }

    fn reflect_delete_key(&mut self, key: &dyn Reflect) -> Result<(), ReflectError> {
        let key = key
            .reflect_as_any()
            .downcast_ref::<String>()
            .ok_or_else(|| ReflectError::ShapeMismatch {
                operation: "reflect_delete_key",
                target: "String key".to_string(),
                source: key.reflect_type_name().to_string(),
            })?;
        match self.remove(key) {
            Some(_) => Ok(()),
            None => Err(ReflectError::KeyNotFound {
                key: key.clone(),
                type_name: type_name::<EntityMap>().to_string(),
            }),
        }
    }

    fn reflect_iter<'a>(
        &'a self,
    ) -> Box<dyn Iterator<Item = (&'a dyn Reflect, &'a dyn Reflect)> + 'a> {
        Box::new(self.0.iter().map(|(k, v)| (k as &dyn Reflect, v.as_ref())))
    }

    fn reflect_length(&self) -> usize {
        self.0.len()
    }

    fn reflect_key_type_info(&self) -> &'static TypeInfo {
        type_info::<String>()
    }

    fn reflect_value_type_info(&self) -> &'static TypeInfo {
        type_info::<Box<dyn Reflect>>()
    }
}

/// Build an [`EntityMap`] from `"key" => value` entries (insertion order kept,
/// duplicate keys replace) — the in-code datum form for tests and fixtures.
#[macro_export]
macro_rules! entity_map {
    ($($key:expr => $value:expr),* $(,)?) => {
        {
            // zero-entry invocations (`entity_map! {}`) don't need `mut`
            #[allow(unused_mut)]
            let mut map = $crate::EntityMap::new();
            $(map.insert($key, $crate::box_reflect($value));)*
            map
        }
    };
}
