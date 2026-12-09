//! The shared lookup registry (ADR 0018/0019): a `JsonPathRegistry<ResolvedDirective>`
//! behind `Arc<Mutex<..>>` — the "pointer table" mapping canonical JSONPath
//! patterns to the directive they resolve to. Shareable across kernel
//! instances and manageable in-program (`register` / `remove` / `names`).

use std::sync::{Arc, Mutex};

use dyn_rt_jsonpath::{
    JsonPathRegistry, PathPattern, PathRegistry, RegexPathTokenizer, SetMode, parse_path,
};

use crate::domain::kernel::ResolvedDirective;
use crate::error::JsonPathRouterError;

/// The shared lookup registry: JSONPath pattern -> [`ResolvedDirective`].
#[derive(Clone)]
pub struct LookupRegistry {
    inner: Arc<Mutex<JsonPathRegistry<ResolvedDirective>>>,
}

impl Default for LookupRegistry {
    fn default() -> Self {
        Self::new()
    }
}

impl LookupRegistry {
    pub fn new() -> Self {
        LookupRegistry {
            inner: Arc::new(Mutex::new(JsonPathRegistry::new())),
        }
    }

    /// Registers `resolved` under the JSONPath `pattern` (e.g. `$.refs.add`).
    /// `FailIfExists`: errors when the name or canonical path is taken.
    pub fn register(
        &self,
        name: &str,
        pattern: &str,
        resolved: ResolvedDirective,
    ) -> Result<(), JsonPathRouterError> {
        let parsed = parse_path(&RegexPathTokenizer, pattern);
        let pattern = PathPattern::new(parsed)?;
        self.inner.lock().expect("registry lock").set(
            name,
            pattern,
            resolved,
            SetMode::FailIfExists,
        )?;
        Ok(())
    }

    /// Removes the entry registered under `name`.
    pub fn remove(&self, name: &str) -> bool {
        self.inner
            .lock()
            .expect("registry lock")
            .remove(name)
            .is_some()
    }

    /// The registered names, in insertion order.
    pub fn names(&self) -> Vec<String> {
        self.inner
            .lock()
            .expect("registry lock")
            .names()
            .into_iter()
            .map(str::to_string)
            .collect()
    }

    /// Number of registered patterns.
    pub fn len(&self) -> usize {
        self.inner.lock().expect("registry lock").len()
    }

    /// Whether the registry is empty.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Resolves a lookup `key` (a JSONPath) to the first score-matched entry's
    /// directive. `Ok(None)` when no pattern matches.
    pub fn resolve(&self, key: &str) -> Result<Option<ResolvedDirective>, JsonPathRouterError> {
        let parsed = parse_path(&RegexPathTokenizer, key);
        let registry = self.inner.lock().expect("registry lock");
        let hits = registry.lineage().matching(&parsed);
        for hit in hits {
            if let Some(entry) = registry.get(&hit.name) {
                return Ok(Some(entry.value.clone()));
            }
        }
        Ok(None)
    }
}
