use std::fmt;

use super::lineage::LineageIndex;
use super::parse::*;

// ---------------------------------------------------------------------------
// The PathRegistry PORT: a named, insertion-ordered store of canonical
// JSONPath patterns with a lineage index attached. The vocabulary (patterns,
// entries, modes, errors) lives here in domain; implementations live in the
// module's adapters — either as separate structures (entries vec + a
// LineageIndex adapter, see `adapters::composed_registry`) or merged into one
// efficient structure (e.g. values stored at trie leaves). The reactive
// signal engine is a SEPARATE layer on top, not part of this registry.
// ---------------------------------------------------------------------------

/// Errors of the [`PathRegistry`].
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PathRegistryError {
    /// The path does not parse to a fully recognized AST (missing root, or an
    /// unrecognized selector — e.g. a filter `[?(...)]`, which is unsupported).
    InvalidPath(String),
    /// `SetMode::FailIfExists` and the name (or the canonical path) is taken.
    AlreadyExists(String),
    /// No entry with this name.
    NotFound(String),
}

impl fmt::Display for PathRegistryError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            PathRegistryError::InvalidPath(msg) => write!(f, "invalid path: {msg}"),
            PathRegistryError::AlreadyExists(msg) => {
                write!(f, "path registry entry already exists: {msg}")
            }
            PathRegistryError::NotFound(msg) => write!(f, "path registry entry not found: {msg}"),
        }
    }
}

impl std::error::Error for PathRegistryError {}

/// A compiled JSONPath pattern, stored canonically: `canonical` is the
/// rendered AST, so `$['a']['b']` and `$.a.b` are the same pattern.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PathPattern {
    pub segments: RecursiveDescentSegments,
    pub canonical: String,
}

impl PathPattern {
    /// Build a pattern from parsed segments, rejecting invalid paths: the
    /// first segment must be the root and no selector may be `Unrecognized`.
    pub fn new(segments: RecursiveDescentSegments) -> Result<Self, PathRegistryError> {
        let flat = flatten(&segments);
        match flat.first() {
            Some(segment) if segment.selector == PathSelector::Root => {}
            _ => {
                return Err(PathRegistryError::InvalidPath(format!(
                    "path must start at the root $: {segments}"
                )));
            }
        }
        for segment in &flat {
            if segment.selector == PathSelector::Unrecognized {
                return Err(PathRegistryError::InvalidPath(format!(
                    "unrecognized selector in {segments}"
                )));
            }
            // filter expressions (`[?(...)]`) parse as plain bracket keys;
            // the registry deliberately does not support them
            if let PathSelector::Key(key) = &segment.selector {
                if key.starts_with('?') {
                    return Err(PathRegistryError::InvalidPath(format!(
                        "filter selectors are not supported in {segments}"
                    )));
                }
            }
        }
        let canonical = segments.to_string();
        Ok(PathPattern {
            segments,
            canonical,
        })
    }

    /// The pattern's segments flattened across descent groups.
    pub fn flat(&self) -> Vec<&PathSegment> {
        flatten(&self.segments)
    }
}

/// Flatten descent groups into one segment list.
fn flatten(segments: &RecursiveDescentSegments) -> Vec<&PathSegment> {
    segments.0.iter().flat_map(|group| group.0.iter()).collect()
}

/// How [`PathRegistry::set`] treats an existing entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SetMode {
    /// Error if the name (or canonical path) is already registered.
    FailIfExists,
    /// Replace the existing entry's pattern+value in place (order preserved).
    Override,
}

/// One registry entry: a name, its canonical pattern, and a payload value
/// (the registry is generic so converter/validator registries, named-path
/// stores, subscription tables etc. can all reuse it).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PathEntry<V> {
    pub name: String,
    pub pattern: PathPattern,
    pub value: V,
}

/// Port: a named, insertion-ordered registry of canonical path patterns with
/// a [`LineageIndex`] attached.
///
/// Iteration (`iter`/`names`) follows insertion order — the defined ordering
/// so output is byte-identical across Rust and TS. Implementations keep their
/// lineage index in sync themselves (via the `LineageIndex` hooks on their
/// own mutations); the port exposes it read-only through [`PathRegistry::lineage`].
///
/// Implementations live in adapters: `adapters::composed_registry::ComposedPathRegistry`
/// keeps the entries and the index as separate structures; a merged adapter
/// (entries stored at index leaves) is equally possible.
pub trait PathRegistry<V = ()> {
    /// Register `pattern` under `name`. `FailIfExists` errors when the name
    /// or the canonical path is taken (by any entry); `Override` replaces the
    /// same-named entry in place. A canonical path owned by a DIFFERENT name
    /// is always an error — two names cannot alias one path.
    fn set(
        &mut self,
        name: &str,
        pattern: PathPattern,
        value: V,
        mode: SetMode,
    ) -> Result<(), PathRegistryError>;

    fn get(&self, name: &str) -> Option<&PathEntry<V>>;

    fn find_canonical(&self, canonical: &str) -> Option<&PathEntry<V>>;

    fn remove(&mut self, name: &str) -> Option<PathEntry<V>>;

    fn len(&self) -> usize;

    fn is_empty(&self) -> bool {
        self.len() == 0
    }

    fn iter(&self) -> Vec<&PathEntry<V>>;

    fn names(&self) -> Vec<&str>;

    /// The lineage index over this registry's patterns (family tree + score
    /// matching), kept in sync by the implementation.
    fn lineage(&self) -> &dyn LineageIndex;
}
