//! The DEFAULT built-in [`LookupProcessor`] implementations (ADR 0023/0024,
//! registered by [`crate::adapters::registry::DefaultLookupRegistry::new`]):
//! - [`HashmapLookupProcessor`] — the default: identity canonicalization and
//!   exact full-comparison lookup in the central map. Works for ANY hashable
//!   reflect value (numbers, booleans, strings, sequences, maps, …).
//! - [`JsonpathLookupProcessor`] — keys are JSONPath strings: canonicalized
//!   to the pattern's canonical form at registration, matched at lookup time
//!   by lineage/score (exact < wildcard < descent < root-level) against a
//!   `JsonPathRegistry` index fed by the change hooks.
//! - [`TypeLookupProcessor`] — keys are canonical type keys
//!   ([`crate::domain::kernel::type_key_of`], e.g. `"i64"`, `"map"`): exact
//!   string match, so rules can key on the TYPE of a value instead of a path.

use dyn_rt_jsonpath::{
    JsonPathRegistry, PathPattern, PathRegistry, RegexPathTokenizer, SetMode, parse_path,
};

use crate::domain::kernel::{HASHMAP_PROCESSOR, JSONPATH_PROCESSOR, LookupKey, TYPE_PROCESSOR};
use crate::domain::processor::{LookupProcessor, RegistryEntries};
use crate::error::KeyRouterError;

/// The default processor: exact hashmap lookup by full value comparison.
pub struct HashmapLookupProcessor;

impl HashmapLookupProcessor {
    pub fn new() -> Self {
        HashmapLookupProcessor
    }
}

impl Default for HashmapLookupProcessor {
    fn default() -> Self {
        Self::new()
    }
}

impl LookupProcessor for HashmapLookupProcessor {
    fn processor_type(&self) -> &str {
        HASHMAP_PROCESSOR
    }

    fn canonicalize(&self, key: &LookupKey) -> Result<LookupKey, KeyRouterError> {
        // identity: the central map's own Hash/Eq (stable-string based) is the
        // canonical form
        Ok(key.clone())
    }

    fn on_registered(&mut self, _name: &str, _key: &LookupKey) -> Result<(), KeyRouterError> {
        // no index needed — lookup reads the central map directly
        Ok(())
    }

    fn on_removed(&mut self, _name: &str, _key: &LookupKey) {}

    fn lookup(&self, query: &LookupKey, entries: &RegistryEntries) -> Vec<LookupKey> {
        match entries.get(query) {
            Some(_) => vec![query.clone()],
            None => Vec::new(),
        }
    }
}

/// The jsonpath processor: keys are JSONPath pattern strings. Registration
/// canonicalizes via [`PathPattern`] (so `$.a` and `$['a']` are the same
/// canonical key and collide under `FailIfExists`); the change hooks keep a
/// `JsonPathRegistry<LookupKey>` index (pattern -> canonical key); lookup
/// parses the query and score-matches it against that index.
pub struct JsonpathLookupProcessor {
    index: JsonPathRegistry<LookupKey>,
}

impl JsonpathLookupProcessor {
    pub fn new() -> Self {
        JsonpathLookupProcessor {
            index: JsonPathRegistry::new(),
        }
    }

    /// Whether `key` is a genuine string: string scalar present and no
    /// bool/i64/f64 scalar. (Wire enums extract variant-exactly, so a
    /// toml string "42" has no i64 scalar; a native i64 42 does.)
    fn is_string_key(key: &LookupKey) -> bool {
        key.0.reflect_scalar_string().is_some()
            && key.0.reflect_scalar_i64().is_none()
            && key.0.reflect_scalar_bool().is_none()
            && key.0.reflect_scalar_f64().is_none()
    }

    /// Parses `key` as a JSONPath and returns its canonical form as a key.
    fn canonical_key(key: &LookupKey) -> Result<LookupKey, KeyRouterError> {
        if !Self::is_string_key(key) {
            return Err(KeyRouterError::Registry {
                message: format!(
                    "jsonpath processor keys must be strings, got '{}'",
                    key.stable_string()
                ),
            });
        }
        let path = key.0.reflect_scalar_string().expect("string key");
        let pattern = PathPattern::new(parse_path(&RegexPathTokenizer, &path))?;
        Ok(LookupKey::new(pattern.canonical))
    }
}

impl Default for JsonpathLookupProcessor {
    fn default() -> Self {
        Self::new()
    }
}

impl LookupProcessor for JsonpathLookupProcessor {
    fn processor_type(&self) -> &str {
        JSONPATH_PROCESSOR
    }

    fn canonicalize(&self, key: &LookupKey) -> Result<LookupKey, KeyRouterError> {
        Self::canonical_key(key)
    }

    fn on_registered(&mut self, name: &str, key: &LookupKey) -> Result<(), KeyRouterError> {
        // hooks fire for EVERY registration (all processors maintain their
        // index); keys that are not strings are not this processor's kind —
        // skip them (canonicalize is the strict gate for jsonpath keys)
        if !Self::is_string_key(key) {
            return Ok(());
        }
        let path = key.0.reflect_scalar_string().expect("string key");
        // a string that is not a valid path is a foreign key (registered
        // under another processor) — skip it; canonicalize is the strict gate
        let Ok(pattern) = PathPattern::new(parse_path(&RegexPathTokenizer, &path)) else {
            return Ok(());
        };
        // Override: the central map already enforced the register mode; the
        // index just mirrors the current (name -> canonical key) state
        self.index
            .set(name, pattern, key.clone(), SetMode::Override)?;
        Ok(())
    }

    fn on_removed(&mut self, name: &str, _key: &LookupKey) {
        self.index.remove(name);
    }

    fn lookup(&self, query: &LookupKey, _entries: &RegistryEntries) -> Vec<LookupKey> {
        if !Self::is_string_key(query) {
            return Vec::new();
        }
        let path = query.0.reflect_scalar_string().expect("string key");
        let parsed = parse_path(&RegexPathTokenizer, &path);
        self.index
            .lineage()
            .matching(&parsed)
            .into_iter()
            .filter_map(|hit| self.index.get(&hit.name).map(|entry| entry.value.clone()))
            .collect()
    }
}

/// The type (typeid) processor: keys are canonical type-key strings
/// ([`crate::domain::kernel::type_key_of`]); identity canonicalization
/// (string keys only) and exact match in the central map — like the hashmap
/// processor, but restricted to string type keys so the two never collide.
pub struct TypeLookupProcessor;

impl TypeLookupProcessor {
    pub fn new() -> Self {
        TypeLookupProcessor
    }

    /// Whether `key` is a genuine string (same wire-enum check as the
    /// jsonpath processor).
    fn is_string_key(key: &LookupKey) -> bool {
        key.0.reflect_scalar_string().is_some()
            && key.0.reflect_scalar_i64().is_none()
            && key.0.reflect_scalar_bool().is_none()
            && key.0.reflect_scalar_f64().is_none()
    }
}

impl Default for TypeLookupProcessor {
    fn default() -> Self {
        Self::new()
    }
}

impl LookupProcessor for TypeLookupProcessor {
    fn processor_type(&self) -> &str {
        TYPE_PROCESSOR
    }

    fn canonicalize(&self, key: &LookupKey) -> Result<LookupKey, KeyRouterError> {
        if !Self::is_string_key(key) {
            return Err(KeyRouterError::Registry {
                message: format!(
                    "type processor keys must be type-key strings, got '{}'",
                    key.stable_string()
                ),
            });
        }
        Ok(key.clone())
    }

    fn on_registered(&mut self, _name: &str, _key: &LookupKey) -> Result<(), KeyRouterError> {
        Ok(())
    }

    fn on_removed(&mut self, _name: &str, _key: &LookupKey) {}

    fn lookup(&self, query: &LookupKey, entries: &RegistryEntries) -> Vec<LookupKey> {
        if !Self::is_string_key(query) {
            return Vec::new();
        }
        match entries.get(query) {
            Some(_) => vec![query.clone()],
            None => Vec::new(),
        }
    }
}
