//! The `LookupProcessor` port (ADR 0023): how the central [`KeyRegistry`] map
//! is addressed. The registry stores entries in ONE hashmap keyed by
//! [`LookupKey`]; each processor decides (a) how a key is canonicalized
//! before registration, (b) how it is matched at lookup time, and (c) gets
//! change hooks so it can build and maintain its own index.

use std::collections::HashMap;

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

/// Port: a lookup processor for one key kind. Implementations live in
/// `application/kernel/processors.rs` (built-ins) or are registered by users
/// via `LookupRegistry::register_processor`.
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
