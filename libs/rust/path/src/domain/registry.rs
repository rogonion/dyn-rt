use std::fmt;

use super::parse::*;

// ---------------------------------------------------------------------------
// PathRegistry: an insertion-ordered registry of canonical JSONPath patterns
// with kind-aware matching and tree relations (parents/children/ancestors/
// descendants/relatives). Pure path logic — data-side ensure/delete/find go
// through the manipulation module's DynObject; the reactive signal engine is
// a SEPARATE layer on top of this registry, not part of it.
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

    /// The pattern's segments flattened across descent groups (registry
    /// matching is one-to-one per segment; `..` groups flatten away).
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

/// An insertion-ordered registry of canonical path patterns.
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

    // -- relations over the registered pattern tree --------------------------

    /// Entries whose pattern is a PROPER prefix of `pattern` (parents onward).
    pub fn ancestors(&self, pattern: &PathPattern) -> Vec<&PathEntry<V>> {
        let target = pattern.flat();
        self.entries
            .iter()
            .filter(|entry| {
                let candidate = entry.pattern.flat();
                candidate.len() < target.len() && is_prefix(&candidate, &target)
            })
            .collect()
    }

    /// Entries whose pattern is a PROPER extension of `pattern` (children downward).
    pub fn descendants(&self, pattern: &PathPattern) -> Vec<&PathEntry<V>> {
        let target = pattern.flat();
        self.entries
            .iter()
            .filter(|entry| {
                let candidate = entry.pattern.flat();
                candidate.len() > target.len() && is_prefix(&target, &candidate)
            })
            .collect()
    }

    /// The immediate parent entry (pattern length exactly one less), if any.
    pub fn parent(&self, pattern: &PathPattern) -> Option<&PathEntry<V>> {
        let target = pattern.flat();
        self.entries.iter().find(|entry| {
            entry.pattern.flat().len() == target.len().saturating_sub(1) && {
                let candidate = entry.pattern.flat();
                is_prefix(&candidate, &target)
            }
        })
    }

    /// Immediate children entries (pattern length exactly one more).
    pub fn children(&self, pattern: &PathPattern) -> Vec<&PathEntry<V>> {
        let target = pattern.flat();
        self.entries
            .iter()
            .filter(|entry| {
                let candidate = entry.pattern.flat();
                candidate.len() == target.len() + 1 && is_prefix(&target, &candidate)
            })
            .collect()
    }

    /// Entries sharing the same parent as `pattern` (excluding itself).
    pub fn relatives(&self, pattern: &PathPattern) -> Vec<&PathEntry<V>> {
        let target = pattern.flat();
        let parent_len = target.len().saturating_sub(1);
        self.entries
            .iter()
            .filter(|entry| {
                let candidate = entry.pattern.flat();
                candidate.len() == parent_len + 1
                    && candidate.len() > 1
                    && is_prefix(&candidate[..parent_len], &target[..parent_len])
                    && candidate != target
            })
            .collect()
    }

    // -- configured find ------------------------------------------------------

    /// Find registered entries related to `pattern` per `config`: direction
    /// picks ancestors (Up), descendants (Down) or both (Both); `include_self`
    /// additionally returns the entry whose pattern equals `pattern` itself.
    pub fn find(&self, pattern: &PathPattern, config: &FindConfig) -> Vec<&PathEntry<V>> {
        let target = pattern.flat();
        let mut out: Vec<&PathEntry<V>> = Vec::new();
        for entry in &self.entries {
            let candidate = entry.pattern.flat();
            let delta = candidate.len().abs_diff(target.len());
            if let Some(max_depth) = config.max_depth {
                if delta > max_depth {
                    continue;
                }
            }
            let is_self = entry.pattern.canonical == pattern.canonical;
            let directional = match config.direction {
                Direction::Up => candidate.len() < target.len() && is_prefix(&candidate, &target),
                Direction::Down => candidate.len() > target.len() && is_prefix(&target, &candidate),
                Direction::Both => {
                    (candidate.len() < target.len() && is_prefix(&candidate, &target))
                        || (candidate.len() > target.len() && is_prefix(&target, &candidate))
                }
            };
            if directional || (is_self && config.include_self) {
                out.push(entry);
            }
        }
        out
    }

    // -- kind-aware matching --------------------------------------------------

    /// All entries whose pattern matches the concrete `path`, best score
    /// first (stable: insertion order breaks ties).
    pub fn matching(&self, path: &RecursiveDescentSegments) -> Vec<(&PathEntry<V>, PathScore)> {
        let mut hits: Vec<(&PathEntry<V>, PathScore)> = self
            .entries
            .iter()
            .filter_map(|entry| match_score(&entry.pattern, path).map(|score| (entry, score)))
            .collect();
        hits.sort_by_key(|hit| std::cmp::Reverse(hit.1));
        hits
    }
}

/// Structural prefix: `prefix` is a prefix of `of`, segment by segment
/// (wildcard equals wildcard, key equals key, …).
fn is_prefix(prefix: &[&PathSegment], of: &[&PathSegment]) -> bool {
    prefix.len() <= of.len()
        && prefix
            .iter()
            .zip(of.iter())
            .all(|(a, b)| a.selector == b.selector)
}

/// Direction of a [`PathRegistry::find`] call.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Direction {
    /// Parents onward (ancestors).
    Up,
    /// Children downward (descendants).
    Down,
    /// Both directions, optionally including the query path itself.
    #[default]
    Both,
}

/// Configuration for [`PathRegistry::find`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct FindConfig {
    pub direction: Direction,
    /// Include the entry whose pattern equals the query path (Direction::Both).
    pub include_self: bool,
    /// Maximum pattern-length distance from the query path.
    pub max_depth: Option<usize>,
}

impl FindConfig {
    pub fn new(direction: Direction) -> Self {
        FindConfig {
            direction,
            include_self: true,
            max_depth: None,
        }
    }

    pub fn include_self(mut self, include: bool) -> Self {
        self.include_self = include;
        self
    }

    pub fn max_depth(mut self, max_depth: usize) -> Self {
        self.max_depth = Some(max_depth);
        self
    }
}

/// Match score of a pattern against a concrete path: more literal segments
/// first, then fewer wildcards, then longer patterns.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PathScore {
    pub literals: usize,
    pub wildcards: usize,
    pub pattern_len: usize,
}

impl PartialOrd for PathScore {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for PathScore {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        // better score = Greater: more literals, fewer wildcards, longer pattern
        self.literals
            .cmp(&other.literals)
            .then(other.wildcards.cmp(&self.wildcards))
            .then(self.pattern_len.cmp(&other.pattern_len))
    }
}

/// Kind-aware match of `pattern` against a concrete `path`: the pattern must
/// prefix-match the concrete path segment by segment — a literal `Key`
/// matches only the same key, an `Index` only the same index (kind hints from
/// the AST), a `Wildcard` matches any single key or index, a `Slice`/`Union`
/// matches if any member does. Returns the score, or `None` on mismatch.
pub fn match_score(pattern: &PathPattern, path: &RecursiveDescentSegments) -> Option<PathScore> {
    let pattern_segments = pattern.flat();
    let concrete = flatten(path);
    if pattern_segments.len() > concrete.len() {
        return None;
    }
    let mut literals = 0;
    let mut wildcards = 0;
    for (pattern_segment, concrete_segment) in pattern_segments.iter().zip(concrete.iter()) {
        match (&pattern_segment.selector, &concrete_segment.selector) {
            (PathSelector::Root, PathSelector::Root) => literals += 1,
            (PathSelector::Key(a), PathSelector::Key(b)) if a == b => literals += 1,
            (PathSelector::Index(a), PathSelector::Index(b)) if a == b => literals += 1,
            (PathSelector::Wildcard, PathSelector::Key(_))
            | (PathSelector::Wildcard, PathSelector::Index(_)) => wildcards += 1,
            (PathSelector::Union(members), concrete_selector) => {
                if members
                    .iter()
                    .any(|member| selector_matches(&member.selector, concrete_selector))
                {
                    wildcards += 1;
                } else {
                    return None;
                }
            }
            (PathSelector::Slice(slice), PathSelector::Index(index))
                if slice_contains(slice, *index) =>
            {
                wildcards += 1;
            }
            _ => return None,
        }
    }
    Some(PathScore {
        literals,
        wildcards,
        pattern_len: pattern_segments.len(),
    })
}

/// Does a single selector match a concrete selector (kind-aware)?
fn selector_matches(selector: &PathSelector, concrete: &PathSelector) -> bool {
    match (selector, concrete) {
        (PathSelector::Key(a), PathSelector::Key(b)) => a == b,
        (PathSelector::Index(a), PathSelector::Index(b)) => a == b,
        (PathSelector::Wildcard, PathSelector::Key(_))
        | (PathSelector::Wildcard, PathSelector::Index(_)) => true,
        (PathSelector::Slice(slice), PathSelector::Index(index)) => slice_contains(slice, *index),
        (PathSelector::Union(members), concrete) => members
            .iter()
            .any(|member| selector_matches(&member.selector, concrete)),
        _ => false,
    }
}

/// Coarse range check for registry matching: `[start:end:step]` contains
/// `index` when it lies within the start/end bounds (step is ignored here —
/// data-side resolution applies steps exactly).
fn slice_contains(slice: &SliceSelector, index: isize) -> bool {
    if let Some(start) = slice.start {
        if index < start {
            return false;
        }
    }
    if let Some(end) = slice.end {
        if index >= end {
            return false;
        }
    }
    true
}
