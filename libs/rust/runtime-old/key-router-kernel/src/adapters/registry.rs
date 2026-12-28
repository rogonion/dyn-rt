//! The DEFAULT [`LookupRegistry`] adapter (ADR 0023/0024): ONE central hashmap
//! of `LookupKey -> (name, ResolvedDirective)` plus the registered
//! [`LookupProcessor`]s — the "pointer table" mapping keys of any kind to the
//! directive they resolve to. [`DefaultLookupRegistry`] is the `Arc`-shareable
//! handle implementing the domain port (all `&self` via interior mutability);
//! [`KeyRegistry`] is the `&mut` core behind it. Shareable across kernel
//! instances and manageable in-program (`register` / `remove` / `names` /
//! `lookup` / `register_processor`).

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use crate::domain::kernel::{LookupKey, ResolvedDirective};
use crate::domain::processor::{LookupProcessor, LookupRegistry, RegisterMode, RegistryEntries};
use crate::error::KeyRouterError;

use crate::adapters::processors::{
    HashmapLookupProcessor, JsonpathLookupProcessor, TypeLookupProcessor,
};

/// The central registry: entries + processors. All mutations canonicalize
/// through the named processor first, then insert, then fire the change hooks
/// on every processor so each maintains its own index.
pub struct KeyRegistry {
    entries: RegistryEntries,
    by_name: HashMap<String, LookupKey>,
    /// Insertion order of names (names() follows it).
    order: Vec<String>,
    processors: HashMap<String, Box<dyn LookupProcessor>>,
}

impl Default for KeyRegistry {
    fn default() -> Self {
        Self::new()
    }
}

impl KeyRegistry {
    /// A registry with the three built-in processors registered:
    /// `"hashmap"` (default), `"jsonpath"`, and `"type"` (typeid keys).
    pub fn new() -> Self {
        let mut registry = KeyRegistry {
            entries: HashMap::new(),
            by_name: HashMap::new(),
            order: Vec::new(),
            processors: HashMap::new(),
        };
        registry.add_processor(Box::new(HashmapLookupProcessor::new()));
        registry.add_processor(Box::new(JsonpathLookupProcessor::new()));
        registry.add_processor(Box::new(TypeLookupProcessor::new()));
        registry
    }

    /// Registers an additional lookup processor (available as a `type` in
    /// lookup directives and `register` calls).
    pub fn add_processor(&mut self, processor: Box<dyn LookupProcessor>) {
        self.processors
            .insert(processor.processor_type().to_string(), processor);
    }

    /// Whether a processor `type` is registered.
    pub fn has_processor(&self, processor_type: &str) -> bool {
        self.processors.contains_key(processor_type)
    }

    /// The registered processor types.
    pub fn processor_types(&self) -> Vec<String> {
        let mut types: Vec<String> = self.processors.keys().cloned().collect();
        types.sort();
        types
    }

    /// Registers `directive` under `name` + `key`, addressed by
    /// `processor_type`. The key is canonicalized by that processor first;
    /// `mode` is then evaluated on the canonical key and the name.
    pub fn register(
        &mut self,
        processor_type: &str,
        name: &str,
        key: LookupKey,
        directive: ResolvedDirective,
        mode: RegisterMode,
    ) -> Result<(), KeyRouterError> {
        let processor = self.processors.get(processor_type).ok_or_else(|| {
            KeyRouterError::UnknownProcessor {
                processor_type: processor_type.to_string(),
            }
        })?;
        let key = processor.canonicalize(&key)?;
        match mode {
            RegisterMode::FailIfExists => {
                if self.entries.contains_key(&key) || self.by_name.contains_key(name) {
                    return Err(KeyRouterError::Registry {
                        message: format!(
                            "key '{}' or name '{name}' already registered",
                            key.stable_string()
                        ),
                    });
                }
            }
            RegisterMode::Override => {}
        }
        self.entries
            .insert(key.clone(), (name.to_string(), directive));
        if !self.by_name.contains_key(name) {
            self.order.push(name.to_string());
        }
        self.by_name.insert(name.to_string(), key.clone());
        for processor in self.processors.values_mut() {
            processor.on_registered(name, &key)?;
        }
        Ok(())
    }

    /// Removes the entry registered under `name`, firing `on_removed` hooks.
    pub fn remove(&mut self, name: &str) -> bool {
        let Some(key) = self.by_name.remove(name) else {
            return false;
        };
        self.order.retain(|n| n != name);
        self.entries.remove(&key);
        for processor in self.processors.values_mut() {
            processor.on_removed(name, &key);
        }
        true
    }

    /// The registered names, in insertion order.
    pub fn names(&self) -> Vec<String> {
        self.order
            .iter()
            .filter(|n| self.by_name.contains_key(*n))
            .cloned()
            .collect()
    }

    /// Number of registered entries.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Whether the registry is empty.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Resolves `query` under `processor_type` to the best-matching entry's
    /// directive. `Ok(None)` when nothing matches.
    pub fn lookup(
        &self,
        processor_type: &str,
        query: &LookupKey,
    ) -> Result<Option<ResolvedDirective>, KeyRouterError> {
        let processor = self.processors.get(processor_type).ok_or_else(|| {
            KeyRouterError::UnknownProcessor {
                processor_type: processor_type.to_string(),
            }
        })?;
        for key in processor.lookup(query, &self.entries) {
            if let Some((_, directive)) = self.entries.get(&key) {
                return Ok(Some(directive.clone()));
            }
        }
        Ok(None)
    }
}

/// The shared lookup registry handle: `Arc<Mutex<KeyRegistry>>` — the DEFAULT
/// [`LookupRegistry`] port implementation.
#[derive(Clone)]
pub struct DefaultLookupRegistry {
    inner: Arc<Mutex<KeyRegistry>>,
}

impl Default for DefaultLookupRegistry {
    fn default() -> Self {
        Self::new()
    }
}

impl DefaultLookupRegistry {
    pub fn new() -> Self {
        DefaultLookupRegistry {
            inner: Arc::new(Mutex::new(KeyRegistry::new())),
        }
    }
}

impl LookupRegistry for DefaultLookupRegistry {
    /// Registers `directive` under `name` + `key` with processor `processor_type`
    /// (default-ish: pass `HASHMAP_PROCESSOR` for plain keys).
    fn register(
        &self,
        processor_type: &str,
        name: &str,
        key: LookupKey,
        directive: ResolvedDirective,
        mode: RegisterMode,
    ) -> Result<(), KeyRouterError> {
        self.inner.lock().expect("registry lock").register(
            processor_type,
            name,
            key,
            directive,
            mode,
        )
    }

    /// Convenience: register with `RegisterMode::FailIfExists`.
    fn register_new(
        &self,
        processor_type: &str,
        name: &str,
        key: LookupKey,
        directive: ResolvedDirective,
    ) -> Result<(), KeyRouterError> {
        self.register(
            processor_type,
            name,
            key,
            directive,
            RegisterMode::FailIfExists,
        )
    }

    /// Registers an additional lookup processor.
    fn register_processor(&self, processor: Box<dyn LookupProcessor>) {
        self.inner
            .lock()
            .expect("registry lock")
            .add_processor(processor);
    }

    /// Removes the entry registered under `name`.
    fn remove(&self, name: &str) -> bool {
        self.inner.lock().expect("registry lock").remove(name)
    }

    /// The registered names, in insertion order.
    fn names(&self) -> Vec<String> {
        self.inner.lock().expect("registry lock").names()
    }

    /// Number of registered entries.
    fn len(&self) -> usize {
        self.inner.lock().expect("registry lock").len()
    }

    /// Whether the registry is empty.
    fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// The registered processor types.
    fn processor_types(&self) -> Vec<String> {
        self.inner.lock().expect("registry lock").processor_types()
    }

    /// Whether a processor `type` is registered.
    fn has_processor(&self, processor_type: &str) -> bool {
        self.inner
            .lock()
            .expect("registry lock")
            .has_processor(processor_type)
    }

    /// Resolves a lookup `query` under `processor_type` (use
    /// `HASHMAP_PROCESSOR` for the default exact lookup).
    fn lookup(
        &self,
        processor_type: &str,
        query: &LookupKey,
    ) -> Result<Option<ResolvedDirective>, KeyRouterError> {
        self.inner
            .lock()
            .expect("registry lock")
            .lookup(processor_type, query)
    }
}
