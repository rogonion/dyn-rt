use std::fmt;

use super::parse::*;

// ---------------------------------------------------------------------------
// PathRegistry: a named, insertion-ordered store of canonical JSONPath
// patterns. That is its whole mandate — maintaining the ordered path entries
// (set/get/remove/iter). Lineage (family tree) and score matching are NOT
// part of it: they live behind the `LineageIndex` port (see `lineage.rs`),
// with a default trie adapter in `adapters/lineage_trie.rs`. Pure path
// logic; the reactive signal engine is a SEPARATE layer on top, not part of
// this registry.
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

/// A named, insertion-ordered registry of canonical path patterns.
///
/// Iteration (`iter`/`names`) follows insertion order — the defined ordering
/// so output is byte-identical across Rust and TS. Lineage queries and score
/// matching are provided by a [`super::lineage::LineageIndex`] implementation
/// fed through this registry's mutations (see `application::lineage`).
#[derive(Debug, Clone, Default)]
pub struct PathRegistry<V = ()> {
    entries: Vec<PathEntry<V>>,
}

impl<V> PathRegistry<V> {
    pub fn new() -> Self {
        PathRegistry {
            entries: Vec::new(),
        }
    }

    /// Register `pattern` under `name`. `FailIfExists` errors when the name
    /// or the canonical path is taken (by any entry); `Override` replaces the
    /// same-named entry in place. A canonical path owned by a DIFFERENT name
    /// is always an error — two names cannot alias one path.
    pub fn set(
        &mut self,
        name: &str,
        pattern: PathPattern,
        value: V,
        mode: SetMode,
    ) -> Result<(), PathRegistryError> {
        if let Some(other) = self
            .entries
            .iter()
            .find(|entry| entry.pattern.canonical == pattern.canonical && entry.name != name)
        {
            return Err(PathRegistryError::AlreadyExists(format!(
                "canonical path {} is already registered as {:?}",
                pattern.canonical, other.name
            )));
        }
        match self.entries.iter_mut().find(|entry| entry.name == name) {
            Some(slot) => match mode {
                SetMode::FailIfExists => Err(PathRegistryError::AlreadyExists(name.to_string())),
                SetMode::Override => {
                    slot.pattern = pattern;
                    slot.value = value;
                    Ok(())
                }
            },
            None => {
                self.entries.push(PathEntry {
                    name: name.to_string(),
                    pattern,
                    value,
                });
                Ok(())
            }
        }
    }

    pub fn get(&self, name: &str) -> Option<&PathEntry<V>> {
        self.entries.iter().find(|entry| entry.name == name)
    }

    pub fn find_canonical(&self, canonical: &str) -> Option<&PathEntry<V>> {
        self.entries
            .iter()
            .find(|entry| entry.pattern.canonical == canonical)
    }

    pub fn remove(&mut self, name: &str) -> Option<PathEntry<V>> {
        let position = self.entries.iter().position(|entry| entry.name == name)?;
        Some(self.entries.remove(position))
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn iter(&self) -> impl Iterator<Item = &PathEntry<V>> {
        self.entries.iter()
    }

    pub fn names(&self) -> Vec<&str> {
        self.entries
            .iter()
            .map(|entry| entry.name.as_str())
            .collect()
    }
}
