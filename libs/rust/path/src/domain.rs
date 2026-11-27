//! JSONPath AST: the deconstructed form of a JSONPath string.
//!
//! A path like `$.store.book[0].title` parses into [`RecursiveDescentSegments`]:
//! a list of [`RecursiveDescentSegment`]s separated by the recursive descent
//! operator `..`, each holding a linear sequence of [`PathSegment`]s.
//!
//! The AST shape and selector rendering follow the Rust reference port
//! (dyn-rt-rs-old-3). The descent-group joining rules in [`fmt::Display`]
//! follow go's `String()` (the one piece old-3 left unimplemented): keys that
//! are plain identifiers join with `.`, everything else (bracketed keys,
//! indices, slices, unions) attaches directly, and descent groups join
//! with `..`.

use std::fmt;

/// A JSONPath string, e.g. `$.store.book[0].title`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct JsonPath(pub String);

impl JsonPath {
    pub fn new(path: impl Into<String>) -> Self {
        JsonPath(path.into())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for JsonPath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// The deconstructed JSONPath: segments split by the recursive descent
/// operator `..`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct RecursiveDescentSegments(pub Vec<RecursiveDescentSegment>);

/// A sequence of path segments directly connected (by `.` or brackets)
/// without any recursive descent operator.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct RecursiveDescentSegment(pub Vec<PathSegment>);

/// A single atomic segment of a JSONPath.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PathSegment {
    pub access_strategy: AccessStrategy,
    pub selector: PathSelector,
}

/// Hint for how the segment's value is accessed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AccessStrategy {
    /// Can be named or positional (root, wildcard, mixed unions).
    #[default]
    Mixed,
    /// Accessed by key/name.
    Named,
    /// Accessed by sequence index.
    Positional,
}

/// The selector of a single path segment.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum PathSelector {
    /// A token that did not match any known selector form.
    #[default]
    Unrecognized,
    /// The root `$`.
    Root,
    /// The wildcard `*`.
    Wildcard,
    /// A named key.
    Key(String),
    /// A positional index, e.g. `[0]` or `[-1]`.
    Index(isize),
    /// A slice selector, e.g. `[1:5:2]`.
    Slice(SliceSelector),
    /// A union selector, e.g. `['a','b',0]`.
    Union(Vec<PathSegment>),
}

/// A linear-collection slice `[start:end:step]`; each part is optional.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SliceSelector {
    pub start: Option<isize>,
    pub end: Option<isize>,
    pub step: Option<isize>,
}

/// A key renders bare (dot notation) only if it starts with an ASCII letter
/// and contains only ASCII letters, digits, or underscores; otherwise it needs
/// the bracket-quote form `['key']`. Written as an explicit char check (no
/// regex) per ADR 0005.
fn key_needs_brackets(key: &str) -> bool {
    let mut chars = key.chars();
    match chars.next() {
        Some(c) if c.is_ascii_alphabetic() => {}
        _ => return true,
    }
    chars.any(|c| !(c.is_ascii_alphanumeric() || c == '_'))
}

impl fmt::Display for SliceSelector {
    /// Renders `[start:end:step]`, keeping the colons that are needed to
    /// preserve positions, e.g. `[1:5:2]`, `[1:-5]`, `[:5]`, `[::2]`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut s = String::from("[");
        if let Some(start) = self.start {
            s.push_str(&start.to_string());
            s.push(':');
        }
        if let Some(end) = self.end {
            if self.start.is_none() {
                s.push(':');
            }
            s.push_str(&end.to_string());
        }
        if let Some(step) = self.step {
            if self.start.is_none() && self.end.is_none() {
                s.push(':');
            }
            s.push(':');
            s.push_str(&step.to_string());
        }
        s.push(']');
        f.write_str(&s)
    }
}

impl fmt::Display for PathSelector {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            PathSelector::Unrecognized => Ok(()),
            PathSelector::Root => f.write_str("$"),
            PathSelector::Wildcard => f.write_str("*"),
            PathSelector::Key(key) => {
                if key_needs_brackets(key) {
                    write!(f, "['{}']", key)
                } else {
                    f.write_str(key)
                }
            }
            PathSelector::Index(index) => write!(f, "[{}]", index),
            PathSelector::Slice(slice) => write!(f, "{}", slice),
            PathSelector::Union(members) => {
                let parts: Vec<String> = members
                    .iter()
                    .map(|member| {
                        let rendered = member.selector.to_string();
                        // Strip one layer of brackets so members do not double-wrap.
                        if rendered.starts_with('[')
                            && rendered.ends_with(']')
                            && rendered.len() >= 2
                        {
                            rendered[1..rendered.len() - 1].to_string()
                        } else {
                            rendered
                        }
                    })
                    .collect();
                write!(f, "[{}]", parts.join(","))
            }
        }
    }
}

impl fmt::Display for PathSegment {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.selector.fmt(f)
    }
}

impl fmt::Display for RecursiveDescentSegment {
    /// Joins the rendered segments: the first segment stands alone; a segment
    /// rendered in bracket form (`[...]`) attaches directly; anything else is
    /// joined with a `.` separator.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let parts: Vec<String> = self
            .0
            .iter()
            .map(|segment| segment.to_string())
            .filter(|rendered| !rendered.is_empty())
            .collect();
        if parts.is_empty() {
            return Ok(());
        }

        let mut result = parts[0].clone();
        let mut i = 1;
        while i < parts.len() {
            let part = &parts[i];
            let part_is_bracket = part.starts_with('[') && part.ends_with(']');
            if part_is_bracket {
                result.push_str(part);
            } else {
                if !result.ends_with('.') {
                    result.push('.');
                }
                result.push_str(part);
                if i != parts.len() - 1 {
                    let next = &parts[i + 1];
                    let next_is_bracket = next.starts_with('[') && next.ends_with(']');
                    if !next_is_bracket {
                        result.push('.');
                    }
                }
            }
            i += 1;
        }
        f.write_str(&result)
    }
}

impl fmt::Display for RecursiveDescentSegments {
    /// Joins the non-empty descent groups with `..`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let groups: Vec<String> = self
            .0
            .iter()
            .map(|segment| segment.to_string())
            .filter(|rendered| !rendered.is_empty())
            .collect();
        f.write_str(&groups.join(".."))
    }
}
// Ports: roles the core needs from the world. Definitions live HERE in
// domain; implementations live in the module's adapters or in apps.

/// Tokenizer/splitter port used by the path parse use cases.
///
/// Each method is one explicit step of the parse pipeline; implementations
/// (e.g. the regex tokenizer in `dyn-rt-path (adapters)`) provide the actual
/// matching mechanics, named per step.
pub trait PathTokenizer {
    /// Step 1: split a path on the recursive descent operator `..`,
    /// respecting brackets and quotes (a `..` inside `'...'`/`[...]` is not
    /// a delimiter).
    fn split_recursive_descent<'a>(&self, path: &'a str) -> Vec<&'a str>;

    /// Step 2: split a descent part on the dot `.` delimiter, respecting
    /// brackets and quotes.
    fn split_dot_notation<'a>(&self, part: &'a str) -> Vec<&'a str>;

    /// Step 3: split a dot part into bracket contents (the inner text of
    /// each `[...]`) and non-bracket text, e.g. `book[0][3]title` ->
    /// `"book"`, `"0"`, `"3"`, `"title"`.
    fn split_brackets<'a>(&self, part: &'a str) -> Vec<&'a str>;

    /// Step 4a: split a bracket content on union commas `,`, respecting
    /// quotes.
    fn split_union<'a>(&self, content: &'a str) -> Vec<&'a str>;

    /// Step 4b: if the token is a quoted string (`'...'`, `"..."`, `` `...` ``),
    /// return the unquoted content.
    fn extract_quoted(&self, token: &str) -> Option<String>;

    /// Step 4b: if the token is a positional index (`-?digits`), return it.
    fn parse_index(&self, token: &str) -> Option<isize>;

    /// Step 4b: if the token is a slice (`start:end:step`, any part optional),
    /// return it; `None` when the token is not a slice.
    fn parse_slice(&self, token: &str) -> Option<SliceSelector>;
}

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
