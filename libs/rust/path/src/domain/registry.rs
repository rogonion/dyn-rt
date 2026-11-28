use std::collections::BTreeMap;
use std::fmt;

use super::parse::*;

// ---------------------------------------------------------------------------
// PathRegistry: a registry of canonical JSONPath patterns with two views:
// the insertion-ordered `entries` vec (source of truth for iteration and for
// stable tie-breaks in matching) and a `LineageTrie` — a segment trie
// maintained on every set/remove — which answers the family queries
// (parent/ancestors/children/descendants/relatives/find) in tree order,
// nearest relative first, instead of insertion order. Descent (`..`) breaks
// direct lineage: it is a sentinel edge in the trie, and descent patterns
// rank below wildcard patterns in match scores. Pure path logic — data-side
// ensure/delete/find go through the manipulation module's DynObject; the
// reactive signal engine is a SEPARATE layer on top of this registry, not
// part of it.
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

/// A registry of canonical path patterns. Iteration (`iter`/`names`) follows
/// insertion order; lineage queries follow the pattern tree (see
/// [`PathRegistry::ancestors`] and friends).
#[derive(Debug, Clone, Default)]
pub struct PathRegistry<V = ()> {
    entries: Vec<PathEntry<V>>,
    lineage: LineageTrie,
}

impl<V> PathRegistry<V> {
    pub fn new() -> Self {
        PathRegistry {
            entries: Vec::new(),
            lineage: LineageTrie::default(),
        }
    }

    /// Register `pattern` under `name`. `FailIfExists` errors when the name
    /// or the canonical path is taken (by any entry); `Override` replaces the
    /// same-named entry in place. A canonical path owned by a DIFFERENT name
    /// is always an error — two names cannot alias one path. Every accepted
    /// mutation is mirrored into the lineage trie.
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
        let new_keys = lineage_keys(&pattern.segments);
        match self.entries.iter().position(|entry| entry.name == name) {
            Some(position) => match mode {
                SetMode::FailIfExists => Err(PathRegistryError::AlreadyExists(name.to_string())),
                SetMode::Override => {
                    if self.entries[position].pattern.canonical != pattern.canonical {
                        let old_keys = lineage_keys(&self.entries[position].pattern.segments);
                        self.lineage.root.remove(&old_keys, name);
                    }
                    self.entries[position].pattern = pattern;
                    self.entries[position].value = value;
                    self.lineage.root.insert(&new_keys, name);
                    Ok(())
                }
            },
            None => {
                self.entries.push(PathEntry {
                    name: name.to_string(),
                    pattern,
                    value,
                });
                self.lineage.root.insert(&new_keys, name);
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
        let removed = self.entries.remove(position);
        let keys = lineage_keys(&removed.pattern.segments);
        self.lineage.root.remove(&keys, name);
        Some(removed)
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
    //
    // All lineage queries walk the maintained `LineageTrie` and return
    // entries NEAREST FIRST (smallest pattern-length distance, ties broken
    // by canonical path) — a lineage reads parent → grandparent → …, not
    // insertion order.

    /// Entries whose pattern is a PROPER prefix of `pattern` (parents
    /// onward), nearest first: parent, then grandparent, …, root last.
    pub fn ancestors(&self, pattern: &PathPattern) -> Vec<&PathEntry<V>> {
        let keys = lineage_keys(&pattern.segments);
        self.sorted_by_proximity(self.lineage_hits_up(&keys))
    }

    /// Entries whose pattern is a PROPER extension of `pattern` (children
    /// downward), nearest first: children, then grandchildren, …
    pub fn descendants(&self, pattern: &PathPattern) -> Vec<&PathEntry<V>> {
        let keys = lineage_keys(&pattern.segments);
        self.sorted_by_proximity(self.lineage_hits_down(&keys))
    }

    /// The immediate parent entry (the registered prefix one edge shorter),
    /// if any.
    pub fn parent(&self, pattern: &PathPattern) -> Option<&PathEntry<V>> {
        let keys = lineage_keys(&pattern.segments);
        if keys.len() < 2 {
            return None;
        }
        let (node, depth) = self.lineage.root.walk(&keys[..keys.len() - 1]);
        if depth == keys.len() - 1 {
            node.entry
                .as_ref()
                .and_then(|name| self.entry_by_name(name))
        } else {
            None
        }
    }

    /// Immediate children entries (registered patterns exactly one edge
    /// longer), sorted by canonical path.
    pub fn children(&self, pattern: &PathPattern) -> Vec<&PathEntry<V>> {
        let keys = lineage_keys(&pattern.segments);
        let (node, depth) = self.lineage.root.walk(&keys);
        let mut hits: Vec<(usize, &PathEntry<V>)> = Vec::new();
        if depth == keys.len() {
            for child in node.children.values() {
                if let Some(name) = &child.entry {
                    if let Some(entry) = self.entry_by_name(name) {
                        hits.push((1, entry));
                    }
                }
            }
        }
        self.sorted_by_proximity(hits)
    }

    /// Entries sharing the same parent as `pattern` (excluding itself),
    /// sorted by canonical path.
    pub fn relatives(&self, pattern: &PathPattern) -> Vec<&PathEntry<V>> {
        let keys = lineage_keys(&pattern.segments);
        let mut hits: Vec<(usize, &PathEntry<V>)> = Vec::new();
        if keys.len() >= 2 {
            let (parent_node, parent_depth) = self.lineage.root.walk(&keys[..keys.len() - 1]);
            if parent_depth == keys.len() - 1 {
                let self_edge = &keys[keys.len() - 1];
                for (edge, child) in &parent_node.children {
                    if edge == self_edge {
                        continue;
                    }
                    if let Some(name) = &child.entry {
                        if let Some(entry) = self.entry_by_name(name) {
                            hits.push((1, entry));
                        }
                    }
                }
            }
        }
        self.sorted_by_proximity(hits)
    }

    // -- configured find ------------------------------------------------------

    /// Find registered entries related to `pattern` per `config`: direction
    /// picks ancestors (Up), descendants (Down) or both (Both); `include_self`
    /// additionally returns the entry whose pattern equals `pattern` itself.
    /// Results are nearest first (smallest pattern-length distance, ties by
    /// canonical path).
    pub fn find(&self, pattern: &PathPattern, config: &FindConfig) -> Vec<&PathEntry<V>> {
        let keys = lineage_keys(&pattern.segments);
        let mut hits: Vec<(usize, &PathEntry<V>)> = Vec::new();
        if config.include_self {
            if let Some(entry) = self.lineage_hit_self(&keys) {
                hits.push((0, entry));
            }
        }
        match config.direction {
            Direction::Up => hits.extend(self.lineage_hits_up(&keys)),
            Direction::Down => hits.extend(self.lineage_hits_down(&keys)),
            Direction::Both => {
                hits.extend(self.lineage_hits_up(&keys));
                hits.extend(self.lineage_hits_down(&keys));
            }
        }
        if let Some(max_depth) = config.max_depth {
            hits.retain(|(delta, _)| *delta <= max_depth);
        }
        self.sorted_by_proximity(hits)
    }

    // -- lineage trie helpers -------------------------------------------------

    fn entry_by_name(&self, name: &str) -> Option<&PathEntry<V>> {
        self.entries.iter().find(|entry| entry.name == name)
    }

    /// Sort hits by pattern-length distance (nearest first), ties by
    /// canonical path, and strip the distances.
    fn sorted_by_proximity<'a>(
        &'a self,
        mut hits: Vec<(usize, &'a PathEntry<V>)>,
    ) -> Vec<&'a PathEntry<V>> {
        hits.sort_by(|a, b| {
            a.0.cmp(&b.0)
                .then_with(|| a.1.pattern.canonical.cmp(&b.1.pattern.canonical))
        });
        hits.into_iter().map(|(_, entry)| entry).collect()
    }

    /// The entry whose pattern equals `keys` exactly, if registered.
    fn lineage_hit_self(&self, keys: &[String]) -> Option<&PathEntry<V>> {
        let (node, depth) = self.lineage.root.walk(keys);
        if depth == keys.len() {
            node.entry
                .as_ref()
                .and_then(|name| self.entry_by_name(name))
        } else {
            None
        }
    }

    /// Registered entries on the path toward `keys` (proper prefixes), with
    /// their distance from `keys`.
    fn lineage_hits_up(&self, keys: &[String]) -> Vec<(usize, &PathEntry<V>)> {
        let mut hits: Vec<(usize, &PathEntry<V>)> = Vec::new();
        let mut node = &self.lineage.root;
        for depth in 1..keys.len() {
            let Some(child) = node.children.get(&keys[depth - 1]) else {
                break;
            };
            if let Some(name) = &child.entry {
                if let Some(entry) = self.entry_by_name(name) {
                    hits.push((keys.len() - depth, entry));
                }
            }
            node = child;
        }
        hits
    }

    /// Registered entries in the subtree below `keys` (proper extensions),
    /// with their distance from `keys`. Empty when `keys` is not on a
    /// registered path.
    fn lineage_hits_down(&self, keys: &[String]) -> Vec<(usize, &PathEntry<V>)> {
        let mut hits: Vec<(usize, &PathEntry<V>)> = Vec::new();
        let (node, depth) = self.lineage.root.walk(keys);
        if depth == keys.len() {
            self.collect_subtree(node, depth, keys.len(), &mut hits);
        }
        hits
    }

    /// Depth-first collect of the entries in `node`'s subtree; each hit's
    /// distance is measured against `base` (the query path length).
    fn collect_subtree<'a>(
        &'a self,
        node: &'a LineageNode,
        depth: usize,
        base: usize,
        hits: &mut Vec<(usize, &'a PathEntry<V>)>,
    ) {
        for child in node.children.values() {
            if let Some(name) = &child.entry {
                if let Some(entry) = self.entry_by_name(name) {
                    hits.push((depth + 1 - base, entry));
                }
            }
            self.collect_subtree(child, depth + 1, base, hits);
        }
    }

    // -- kind-aware matching --------------------------------------------------

    /// All entries whose pattern matches the concrete `path`, best score
    /// first (stable: insertion order breaks ties). Score tiers, best first:
    /// exact literal patterns (direct family), then wildcard patterns
    /// (cousins — same collection), then recursive-descent patterns (clan —
    /// not necessarily the same lineage), then root-level patterns (the
    /// default, matching everything).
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

// -- lineage trie -----------------------------------------------------------
//
// The family-tree index maintained next to the insertion-ordered entries:
// a trie keyed by rendered segment selectors, with a sentinel edge at every
// recursive-descent (`..`) group boundary — descent breaks direct lineage.

/// Sentinel trie edge for a `..` group boundary (contains NUL, so it can
/// never collide with a rendered selector).
const DESCENT_EDGE: &str = "\u{0}..";

/// Edge keys of a pattern in the lineage trie: each segment's rendered
/// selector, with `DESCENT_EDGE` between descent groups.
fn lineage_keys(segments: &RecursiveDescentSegments) -> Vec<String> {
    let mut keys: Vec<String> = Vec::new();
    for (group_index, group) in segments.0.iter().enumerate() {
        if group_index > 0 {
            keys.push(DESCENT_EDGE.to_string());
        }
        for segment in &group.0 {
            keys.push(segment.selector.to_string());
        }
    }
    keys
}

/// The lineage trie: one node per pattern prefix; a node's `entry` holds the
/// name of the registered entry whose pattern ends exactly there.
#[derive(Debug, Clone, Default)]
struct LineageTrie {
    root: LineageNode,
}

/// One trie node. Children are keyed by rendered selector in a `BTreeMap`, so
/// subtree walks are deterministic (sorted) regardless of insertion order.
#[derive(Debug, Clone, Default)]
struct LineageNode {
    children: BTreeMap<String, LineageNode>,
    entry: Option<String>,
}

impl LineageNode {
    /// Insert `name` at the path `keys`, creating intermediate nodes.
    fn insert(&mut self, keys: &[String], name: &str) {
        if keys.is_empty() {
            self.entry = Some(name.to_string());
            return;
        }
        let child = self.children.entry(keys[0].clone()).or_default();
        child.insert(&keys[1..], name);
    }

    /// Remove `name`'s entry at the path `keys`, pruning emptied nodes.
    /// Returns true when this node became empty.
    fn remove(&mut self, keys: &[String], name: &str) -> bool {
        if keys.is_empty() {
            if self.entry.as_deref() == Some(name) {
                self.entry = None;
            }
            return self.entry.is_none() && self.children.is_empty();
        }
        let key = &keys[0];
        if let Some(child) = self.children.get_mut(key) {
            if child.remove(&keys[1..], name) {
                self.children.remove(key);
            }
        }
        self.entry.is_none() && self.children.is_empty()
    }

    /// Walk as far as possible along `keys`; returns the deepest node reached
    /// and its depth.
    fn walk<'a>(&'a self, keys: &[String]) -> (&'a LineageNode, usize) {
        let mut node = self;
        let mut depth = 0;
        for key in keys {
            match node.children.get(key) {
                Some(child) => {
                    node = child;
                    depth += 1;
                }
                None => break,
            }
        }
        (node, depth)
    }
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

/// Match score of a pattern against a concrete path. Ordering, best first:
/// tier (exact < wildcard < descent < root-default), then more literal
/// segments, then fewer wildcards, then longer patterns.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PathScore {
    /// 0 = exact literals only, 1 = wildcard involved, 2 = recursive descent
    /// involved, 3 = root-level pattern (the "default": `$`, `$[*]`, `$.*`).
    pub tier: u8,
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
        // better score = Greater: lower tier first (exact < wildcard < descent
        // < default), then more literals, fewer wildcards, longer pattern
        other
            .tier
            .cmp(&self.tier)
            .then(self.literals.cmp(&other.literals))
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
    // tier: root-level patterns (`$`, `$[*]`, `$.*`) are the default tier and
    // rank last; descent patterns rank below wildcard patterns (clan, not
    // direct lineage); wildcard/slice/union patterns are the cousin tier;
    // everything else is exact (direct family)
    let descents = pattern.segments.0.len().saturating_sub(1);
    let tier = if pattern_segments.len() <= 2
        && pattern_segments
            .iter()
            .all(|s| matches!(s.selector, PathSelector::Root | PathSelector::Wildcard))
    {
        3
    } else if descents > 0 {
        2
    } else if wildcards > 0 {
        1
    } else {
        0
    };
    Some(PathScore {
        tier,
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
