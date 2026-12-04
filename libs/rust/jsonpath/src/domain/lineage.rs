//! The lineage port (ADR 0002): everything beyond maintaining the ordered
//! path entries of a [`super::registry::PathRegistry`] — the family tree of
//! registered patterns (parent/ancestors/children/descendants/relatives,
//! configured find) and kind-aware score matching of a concrete path.
//!
//! Implementations receive `on_set`/`on_remove` notifications for every
//! registry mutation (driven by `application::lineage::set_with_lineage` /
//! `remove_with_lineage`), so they can maintain — and at scale cache —
//! whatever index they need. The default adapter is
//! `adapters::lineage_trie::TrieLineageIndex` (a segment trie plus a
//! recursive-descent index); users can plug in their own rule-sets.

use dyn_rt_reflect::EntityMap;

use super::parse::*;
use super::registry::PathPattern;

/// Direction of a [`LineageIndex::find`] call.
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

/// Configuration for [`LineageIndex::find`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct FindConfig {
    pub direction: Direction,
    /// Include the entry whose pattern equals the query path.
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

/// One node of a [`LineageIndex::tree`] snapshot: the rendered selector of
/// the edge from the parent (empty for the virtual root), the entry name
/// whose pattern ends exactly here (if any), and the children sorted by edge.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LineageNode {
    pub edge: String,
    pub entry: Option<String>,
    pub children: Vec<LineageNode>,
}

/// The core fields that explain a match score (best first): tier (exact <
/// wildcard < descent < root-level), then more literal segments, then fewer
/// wildcards, then longer patterns. Adapters can plug extra metadata into
/// [`MatchHit::extend`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScoreFields {
    /// 0 = exact literals only, 1 = wildcard involved, 2 = recursive descent
    /// involved, 3 = root-level pattern (`$`, `$[*]`, `$.*` — matches every
    /// path, so least specific; NOT a "default" — defaults are explicit).
    pub tier: u8,
    pub literals: usize,
    pub wildcards: usize,
    pub pattern_len: usize,
}

impl PartialOrd for ScoreFields {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for ScoreFields {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        // better score = Greater: lower tier first (exact < wildcard < descent
        // < root-level), then more literals, fewer wildcards, longer pattern
        other
            .tier
            .cmp(&self.tier)
            .then(self.literals.cmp(&other.literals))
            .then(other.wildcards.cmp(&self.wildcards))
            .then(self.pattern_len.cmp(&other.pattern_len))
    }
}

/// One hit of [`LineageIndex::matching`]: the entry name, the core score
/// fields, and an open `extend` map for adapter-plugged scoring metadata.
#[derive(Debug, Clone)]
pub struct MatchHit {
    pub name: String,
    pub score: ScoreFields,
    pub extend: EntityMap,
}

/// Port: a lineage index over a [`super::registry::PathRegistry`]'s patterns.
///
/// All query methods return entry NAMES (resolve them to entries via
/// `PathRegistry::get`), nearest first (smallest pattern-length distance,
/// ties broken by canonical path) — a lineage reads parent → grandparent → …,
/// not insertion order.
pub trait LineageIndex {
    /// Notification hook: `name` was registered (or overridden) with
    /// `pattern`. Called after every successful `PathRegistry::set`.
    fn on_set(&mut self, name: &str, pattern: &PathPattern);

    /// Notification hook: `name` (previously `pattern`) was removed. Called
    /// after every successful `PathRegistry::remove`.
    fn on_remove(&mut self, name: &str, pattern: &PathPattern);

    /// The entry whose pattern equals `pattern`, if registered.
    fn self_entry(&self, pattern: &PathPattern) -> Option<String>;

    /// Entries whose pattern is a proper prefix of `pattern`, nearest first.
    fn ancestors(&self, pattern: &PathPattern) -> Vec<String>;

    /// Entries whose pattern is a proper extension of `pattern`, nearest first.
    fn descendants(&self, pattern: &PathPattern) -> Vec<String>;

    /// The immediate parent entry, if any.
    fn parent(&self, pattern: &PathPattern) -> Option<String>;

    /// Immediate children entries, sorted by canonical path.
    fn children(&self, pattern: &PathPattern) -> Vec<String>;

    /// Entries sharing the same parent as `pattern` (excluding itself).
    fn relatives(&self, pattern: &PathPattern) -> Vec<String>;

    /// Entries related to `pattern` per `config` (direction / include_self /
    /// max_depth), nearest first.
    fn find(&self, pattern: &PathPattern, config: &FindConfig) -> Vec<String>;

    /// All entries whose pattern matches the concrete `path`, best score
    /// first (stable: registration order breaks ties).
    fn matching(&self, path: &RecursiveDescentSegments) -> Vec<MatchHit>;

    /// The tree structure of the currently registered patterns (DFS
    /// snapshot, children sorted by edge).
    fn tree(&self) -> LineageNode;

    /// The single linear vec: all entry names in DFS pre-order.
    fn linear(&self) -> Vec<String>;
}

/// Kind-aware score of `pattern` against a concrete `path`. A pattern WITHOUT
/// recursive descent must prefix-match the concrete path segment by segment —
/// a literal `Key` matches only the same key, an `Index` only the same index,
/// a `Wildcard` matches any single key or index, a `Slice`/`Union` matches if
/// any member does. A pattern WITH recursive descent (`$..book..price`)
/// matches when its flattened selectors appear as a SUBSEQUENCE of the
/// concrete path (kind-aware) — `$..price` matches `$.store.book[0].price`.
/// Returns the score fields, or `None` on mismatch.
pub fn score_pattern(
    pattern: &PathPattern,
    path: &RecursiveDescentSegments,
) -> Option<ScoreFields> {
    let pattern_segments = pattern.flat();
    let concrete = flatten(path);
    let descents = pattern.segments.0.len().saturating_sub(1);
    if descents > 0 {
        // descent pattern: subsequence match, tier 2 (clan, not direct lineage)
        let mut rest = concrete.iter();
        let mut literals = 0;
        let mut wildcards = 0;
        for pattern_segment in &pattern_segments {
            let mut found = false;
            for concrete_segment in rest.by_ref() {
                let hit = match (&pattern_segment.selector, &concrete_segment.selector) {
                    (PathSelector::Root, PathSelector::Root) => true,
                    (pattern_selector, concrete_selector) => {
                        selector_matches(pattern_selector, concrete_selector)
                    }
                };
                if hit {
                    match &pattern_segment.selector {
                        PathSelector::Root | PathSelector::Key(_) | PathSelector::Index(_) => {
                            literals += 1
                        }
                        _ => wildcards += 1,
                    }
                    found = true;
                    break;
                }
            }
            if !found {
                return None;
            }
        }
        return Some(ScoreFields {
            tier: 2,
            literals,
            wildcards,
            pattern_len: pattern_segments.len(),
        });
    }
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
    // tier: root-level patterns (`$`, `$[*]`, `$.*`) match every path, so
    // they are the LEAST specific and rank last — that is plain path
    // specificity, not a "default" meaning (a default is the consumer's
    // explicit choice, e.g. a dedicated slot/flag, never inferred from `$`);
    // wildcard/slice/union patterns are the cousin tier; everything else is
    // exact (direct family)
    let tier = if pattern_segments.len() <= 2
        && pattern_segments
            .iter()
            .all(|s| matches!(s.selector, PathSelector::Root | PathSelector::Wildcard))
    {
        3
    } else if wildcards > 0 {
        1
    } else {
        0
    };
    Some(ScoreFields {
        tier,
        literals,
        wildcards,
        pattern_len: pattern_segments.len(),
    })
}

/// Does a single selector match a concrete selector (kind-aware)?
pub fn selector_matches(selector: &PathSelector, concrete: &PathSelector) -> bool {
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

/// Coarse range check for scoring: `[start:end:step]` contains `index` when
/// it lies within the start/end bounds (step is ignored here — data-side
/// resolution applies steps exactly).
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

/// Flatten descent groups into one segment list.
fn flatten(segments: &RecursiveDescentSegments) -> Vec<&PathSegment> {
    segments.0.iter().flat_map(|group| group.0.iter()).collect()
}
