//! Default [`PathRegistry`] adapter: the ordered entries vec and a
//! [`LineageIndex`] kept as SEPARATE structures, wired together through the
//! index's `on_set`/`on_remove` hooks on every mutation. Pass any
//! `LineageIndex` implementation via [`ComposedPathRegistry::with_index`];
//! a merged single-structure adapter (entries at index leaves) can implement
//! the port directly instead.

use crate::adapters::lineage_trie::TrieLineageIndex;
use crate::domain::lineage::LineageIndex;
use crate::domain::registry::{PathEntry, PathPattern, PathRegistry, PathRegistryError, SetMode};

/// The default [`PathRegistry`] port implementation: an insertion-ordered
/// entries vec plus a lineage index (the trie by default).
pub struct ComposedPathRegistry<V = (), L: LineageIndex = TrieLineageIndex> {
    entries: Vec<PathEntry<V>>,
    index: L,
}

impl<V> ComposedPathRegistry<V, TrieLineageIndex> {
    pub fn new() -> Self {
        ComposedPathRegistry {
            entries: Vec::new(),
            index: TrieLineageIndex::new(),
        }
    }
}

impl<V> Default for ComposedPathRegistry<V, TrieLineageIndex> {
    fn default() -> Self {
        Self::new()
    }
}

impl<V, L: LineageIndex> ComposedPathRegistry<V, L> {
    /// A registry with a custom lineage index implementation.
    pub fn with_index(index: L) -> Self {
        ComposedPathRegistry {
            entries: Vec::new(),
            index,
        }
    }

    /// The lineage index in use (exposed for direct queries/snapshots).
    pub fn index(&self) -> &L {
        &self.index
    }
}

impl<V, L: LineageIndex> PathRegistry<V> for ComposedPathRegistry<V, L> {
    fn set(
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
        match self.entries.iter().position(|entry| entry.name == name) {
            Some(position) => match mode {
                SetMode::FailIfExists => Err(PathRegistryError::AlreadyExists(name.to_string())),
                SetMode::Override => {
                    // keep the index in sync: a changed canonical path is a
                    // remove + set; an unchanged one is a plain refresh
                    if self.entries[position].pattern.canonical != pattern.canonical {
                        let old = self.entries[position].pattern.clone();
                        self.index.on_remove(name, &old);
                        self.entries[position].pattern = pattern.clone();
                        self.index.on_set(name, &pattern);
                    } else {
                        self.index.on_set(name, &pattern);
                    }
                    self.entries[position].value = value;
                    Ok(())
                }
            },
            None => {
                self.entries.push(PathEntry {
                    name: name.to_string(),
                    pattern: pattern.clone(),
                    value,
                });
                self.index.on_set(name, &pattern);
                Ok(())
            }
        }
    }

    fn get(&self, name: &str) -> Option<&PathEntry<V>> {
        self.entries.iter().find(|entry| entry.name == name)
    }

    fn find_canonical(&self, canonical: &str) -> Option<&PathEntry<V>> {
        self.entries
            .iter()
            .find(|entry| entry.pattern.canonical == canonical)
    }

    fn remove(&mut self, name: &str) -> Option<PathEntry<V>> {
        let position = self.entries.iter().position(|entry| entry.name == name)?;
        let removed = self.entries.remove(position);
        self.index.on_remove(name, &removed.pattern);
        Some(removed)
    }

    fn len(&self) -> usize {
        self.entries.len()
    }

    fn iter(&self) -> Vec<&PathEntry<V>> {
        self.entries.iter().collect()
    }

    fn names(&self) -> Vec<&str> {
        self.entries
            .iter()
            .map(|entry| entry.name.as_str())
            .collect()
    }

    fn lineage(&self) -> &dyn LineageIndex {
        &self.index
    }
}
