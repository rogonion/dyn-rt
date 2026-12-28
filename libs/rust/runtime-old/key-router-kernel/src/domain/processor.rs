//! The `LookupProcessor` port (ADR 0023): how the central [`KeyRegistry`] map
//! is addressed. The registry stores entries in ONE hashmap keyed by
//! [`LookupKey`]; each processor decides (a) how a key is canonicalized
//! before registration, (b) how it is matched at lookup time, and (c) gets
//! change hooks so it can build and maintain its own index.

use std::collections::HashMap;
use std::sync::Arc;

use crate::error::KeyRouterError;

use super::kernel::LookupKey;

/// Registration mode for a new entry (evaluated AFTER processor
/// canonicalization, on the canonical key).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RegisterMode {
    /// Error when the canonical key or the name is already taken.
    FailIfExists,
    /// Replace the existing entry's directive in place (order preserved).
    Override,
}

/// One registered entry as seen by processors: `(name, canonical key)` plus
/// the directive payload.
pub type RegistryEntries = HashMap<LookupKey, (String, crate::domain::kernel::ResolvedDirective)>;

/// PORT: the shared lookup registry — the "pointer table" mapping
/// [`LookupKey`]s of any kind to the [`crate::domain::kernel::ResolvedDirective`]
/// they resolve to, plus the registered [`LookupProcessor`]s. All `&self`
/// (interior mutability), so the handle is `Arc`-shareable across kernel
/// instances and manageable in-program even after launch. Override-able: the
/// kernel holds an `Arc<dyn LookupRegistry>` and exposes it; the default is
/// [`crate::adapters::registry::DefaultLookupRegistry`].
pub trait LookupRegistry {
    /// Registers `directive` under `name` + `key`, addressed by
    /// `processor_type`. The key is canonicalized by that processor first;
    /// `mode` is then evaluated on the canonical key and the name.
    fn register(
        &self,
        processor_type: &str,
        name: &str,
        key: LookupKey,
        directive: crate::domain::kernel::ResolvedDirective,
        mode: RegisterMode,
    ) -> Result<(), KeyRouterError>;

    /// Convenience: register with [`RegisterMode::FailIfExists`].
    fn register_new(
        &self,
        processor_type: &str,
        name: &str,
        key: LookupKey,
        directive: crate::domain::kernel::ResolvedDirective,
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
    fn register_processor(&self, processor: Box<dyn LookupProcessor>);

    /// Removes the entry registered under `name`. Returns true when it existed.
    fn remove(&self, name: &str) -> bool;

    /// The registered names, in insertion order.
    fn names(&self) -> Vec<String>;

    /// Number of registered entries.
    fn len(&self) -> usize;

    /// Whether the registry is empty.
    fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// The registered processor types (sorted).
    fn processor_types(&self) -> Vec<String>;

    /// Whether a processor `type` is registered.
    fn has_processor(&self, processor_type: &str) -> bool;

    /// Resolves a lookup `query` under `processor_type` to the best-matching
    /// entry's directive. `Ok(None)` when nothing matches.
    fn lookup(
        &self,
        processor_type: &str,
        query: &LookupKey,
    ) -> Result<Option<crate::domain::kernel::ResolvedDirective>, KeyRouterError>;
}

/// Port: a lookup processor for one key kind. Implementations live in
/// `adapters/processors.rs` (built-ins) or are registered by users
/// via [`LookupRegistry::register_processor`].
pub trait LookupProcessor {
    /// The `type` string used in lookup directives and `register` calls
    /// (e.g. `"hashmap"`, `"jsonpath"`).
    fn processor_type(&self) -> &str;

    /// Canonicalize `key` before it enters the central map. Returning `Err`
    /// rejects the registration (e.g. a non-path string for the jsonpath
    /// processor). The canonical key is what duplicate detection and the
    /// central hashmap use.
    fn canonicalize(&self, key: &LookupKey) -> Result<LookupKey, KeyRouterError>;

    /// Hook fired after an entry was centrally registered (canonical key).
    /// Processors build/update their index here (e.g. jsonpath feeds its
    /// trie/lineage index).
    fn on_registered(&mut self, name: &str, key: &LookupKey) -> Result<(), KeyRouterError>;

    /// Hook fired after an entry was centrally removed.
    fn on_removed(&mut self, name: &str, key: &LookupKey);

    /// Find the entries matching `query`, best first (entry keys, canonical).
    /// `entries` is the central map (the default hashmap processor reads it
    /// directly; indexed processors use their own index built via the hooks).
    fn lookup(&self, query: &LookupKey, entries: &RegistryEntries) -> Vec<LookupKey>;
}

// Forwarding impl over Arc: a shared `Arc<dyn LookupRegistry>` is itself a
// full registry (composition roots hold it behind one handle — ADR 0024).

impl<T: LookupRegistry + ?Sized> LookupRegistry for Arc<T> {
    fn register(
        &self,
        processor_type: &str,
        name: &str,
        key: crate::domain::kernel::LookupKey,
        directive: crate::domain::kernel::ResolvedDirective,
        mode: crate::domain::processor::RegisterMode,
    ) -> Result<(), crate::error::KeyRouterError> {
        (**self).register(processor_type, name, key, directive, mode)
    }

    fn remove(&self, name: &str) -> bool {
        (**self).remove(name)
    }

    fn names(&self) -> Vec<String> {
        (**self).names()
    }

    fn len(&self) -> usize {
        (**self).len()
    }

    fn processor_types(&self) -> Vec<String> {
        (**self).processor_types()
    }

    fn has_processor(&self, processor_type: &str) -> bool {
        (**self).has_processor(processor_type)
    }

    fn register_processor(&self, processor: Box<dyn LookupProcessor>) {
        (**self).register_processor(processor)
    }

    fn lookup(
        &self,
        processor_type: &str,
        query: &crate::domain::kernel::LookupKey,
    ) -> Result<Option<crate::domain::kernel::ResolvedDirective>, crate::error::KeyRouterError>
    {
        (**self).lookup(processor_type, query)
    }
}
