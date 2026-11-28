//! Lineage use cases: driving a [`LineageIndex`] port from a
//! [`PathRegistry`]'s mutations and resolving the index's name-based query
//! results back to entries. The registry itself stays a dumb ordered store;
//! all tree/score logic lives in the index implementation.

use crate::domain::lineage::{FindConfig, LineageIndex, MatchHit};
use crate::domain::parse::RecursiveDescentSegments;
use crate::domain::registry::{PathEntry, PathPattern, PathRegistry, PathRegistryError, SetMode};

/// Register `pattern` under `name` in `registry` and notify `lineage`.
///
/// On `Override` with a changed canonical path, the index is told
/// `on_remove` (old pattern) then `on_set` (new pattern); otherwise a plain
/// `on_set` refresh. The registry mutation is applied first; the hook only
/// runs when the mutation succeeded.
pub fn set_with_lineage<V>(
    registry: &mut PathRegistry<V>,
    lineage: &mut dyn LineageIndex,
    name: &str,
    pattern: PathPattern,
    value: V,
    mode: SetMode,
) -> Result<(), PathRegistryError> {
    let old = registry.get(name).map(|entry| entry.pattern.clone());
    registry.set(name, pattern.clone(), value, mode)?;
    match &old {
        Some(old_pattern) if old_pattern.canonical != pattern.canonical => {
            lineage.on_remove(name, old_pattern);
            lineage.on_set(name, &pattern);
        }
        _ => lineage.on_set(name, &pattern),
    }
    Ok(())
}

/// Remove `name` from `registry` and notify `lineage`.
pub fn remove_with_lineage<V>(
    registry: &mut PathRegistry<V>,
    lineage: &mut dyn LineageIndex,
    name: &str,
) -> Option<PathEntry<V>> {
    let removed = registry.remove(name)?;
    lineage.on_remove(name, &removed.pattern);
    Some(removed)
}

fn resolve<V>(registry: &PathRegistry<V>, names: Vec<String>) -> Vec<&PathEntry<V>> {
    names.iter().filter_map(|name| registry.get(name)).collect()
}

/// The entry whose pattern equals `pattern`, via the index.
pub fn lineage_self<'a, V>(
    registry: &'a PathRegistry<V>,
    lineage: &dyn LineageIndex,
    pattern: &PathPattern,
) -> Option<&'a PathEntry<V>> {
    lineage
        .self_entry(pattern)
        .and_then(|name| registry.get(&name))
}

/// Ancestors of `pattern` via the index, nearest first, resolved to entries.
pub fn lineage_ancestors<'a, V>(
    registry: &'a PathRegistry<V>,
    lineage: &dyn LineageIndex,
    pattern: &PathPattern,
) -> Vec<&'a PathEntry<V>> {
    resolve(registry, lineage.ancestors(pattern))
}

/// Descendants of `pattern` via the index, nearest first, resolved to entries.
pub fn lineage_descendants<'a, V>(
    registry: &'a PathRegistry<V>,
    lineage: &dyn LineageIndex,
    pattern: &PathPattern,
) -> Vec<&'a PathEntry<V>> {
    resolve(registry, lineage.descendants(pattern))
}

/// Immediate parent of `pattern` via the index, resolved to an entry.
pub fn lineage_parent<'a, V>(
    registry: &'a PathRegistry<V>,
    lineage: &dyn LineageIndex,
    pattern: &PathPattern,
) -> Option<&'a PathEntry<V>> {
    lineage.parent(pattern).and_then(|name| registry.get(&name))
}

/// Immediate children of `pattern` via the index, resolved to entries.
pub fn lineage_children<'a, V>(
    registry: &'a PathRegistry<V>,
    lineage: &dyn LineageIndex,
    pattern: &PathPattern,
) -> Vec<&'a PathEntry<V>> {
    resolve(registry, lineage.children(pattern))
}

/// Relatives (same parent) of `pattern` via the index, resolved to entries.
pub fn lineage_relatives<'a, V>(
    registry: &'a PathRegistry<V>,
    lineage: &dyn LineageIndex,
    pattern: &PathPattern,
) -> Vec<&'a PathEntry<V>> {
    resolve(registry, lineage.relatives(pattern))
}

/// Configured find via the index, nearest first, resolved to entries.
pub fn lineage_find<'a, V>(
    registry: &'a PathRegistry<V>,
    lineage: &dyn LineageIndex,
    pattern: &PathPattern,
    config: &FindConfig,
) -> Vec<&'a PathEntry<V>> {
    resolve(registry, lineage.find(pattern, config))
}

/// Score-matched entries for a concrete `path` via the index, best score
/// first, resolved to entries (hits keep their `extend` map).
pub fn lineage_matching<'a, V>(
    registry: &'a PathRegistry<V>,
    lineage: &dyn LineageIndex,
    path: &RecursiveDescentSegments,
) -> Vec<(&'a PathEntry<V>, MatchHit)> {
    lineage
        .matching(path)
        .into_iter()
        .filter_map(|hit| registry.get(&hit.name).map(|entry| (entry, hit)))
        .collect()
}
