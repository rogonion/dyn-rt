//! Default [`LineageIndex`] adapter: a segment trie (the family tree) plus a
//! recursive-descent index.
//!
//! The trie is keyed by rendered segment selectors with a sentinel edge at
//! every `..` group boundary, so exact paths form direct lineage and descent
//! patterns keep their own branch. The descent index additionally matches
//! registered descent patterns (`$..book`, `$..book..price`, …) by
//! *subsequence* against a query's flattened segments (wildcards match any
//! single segment), so for a query like `$.store.book[0].price` those
//! patterns join the ancestors result at their effective depth. Children /
//! descendants / relatives stay exact-trie.

use std::collections::{BTreeMap, HashMap};

use dyn_rt_reflect::EntityMap;

use crate::domain::lineage::{
    Direction, FindConfig, LineageIndex, LineageNode, MatchHit, score_pattern, selector_matches,
};
use crate::domain::parse::{PathSegment, PathSelector, RecursiveDescentSegments};
use crate::domain::registry::PathPattern;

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

/// A registered pattern that involves recursive descent, indexed by its
/// flattened segments sans root for subsequence matching.
#[derive(Debug, Clone)]
struct DescentEntry {
    name: String,
    canonical: String,
    segments: Vec<PathSelector>,
}

/// The default [`LineageIndex`]: segment trie + descent index, fed through
/// the `on_set`/`on_remove` hooks.
#[derive(Debug, Clone, Default)]
pub struct TrieLineageIndex {
    root: TrieNode,
    /// name -> pattern, for hook bookkeeping and stable matching order
    by_name: HashMap<String, PathPattern>,
    /// registration order (stable tie-break for matching)
    order: Vec<String>,
    /// registered patterns that contain `..`
    descents: Vec<DescentEntry>,
}

/// One trie node. Children are keyed by rendered selector in a `BTreeMap`, so
/// subtree walks are deterministic (sorted) regardless of insertion order.
#[derive(Debug, Clone, Default)]
struct TrieNode {
    children: BTreeMap<String, TrieNode>,
    entry: Option<String>,
}

impl TrieNode {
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
    fn walk<'a>(&'a self, keys: &[String]) -> (&'a TrieNode, usize) {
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

    /// DFS pre-order snapshot of the subtree into a [`LineageNode`].
    fn snapshot(&self, edge: &str) -> LineageNode {
        LineageNode {
            edge: edge.to_string(),
            entry: self.entry.clone(),
            children: self
                .children
                .iter()
                .map(|(key, child)| child.snapshot(key))
                .collect(),
        }
    }

    /// DFS pre-order collect of entry names.
    fn collect_linear(&self, out: &mut Vec<String>) {
        if let Some(name) = &self.entry {
            out.push(name.clone());
        }
        for child in self.children.values() {
            child.collect_linear(out);
        }
    }
}

impl LineageIndex for TrieLineageIndex {
    fn on_set(&mut self, name: &str, pattern: &PathPattern) {
        // re-set of an existing name with a different pattern: drop the old
        // index entries first
        if let Some(old) = self.by_name.get(name) {
            if old.canonical != pattern.canonical {
                let old_keys = lineage_keys(&old.segments);
                self.root.remove(&old_keys, name);
                self.descents.retain(|entry| entry.name != name);
            }
        } else {
            self.order.push(name.to_string());
        }
        let keys = lineage_keys(&pattern.segments);
        self.root.insert(&keys, name);
        let descents = pattern.segments.0.len().saturating_sub(1);
        if descents > 0 {
            let segments = pattern
                .flat()
                .into_iter()
                .skip(1) // drop the root
                .map(|segment| segment.selector.clone())
                .collect();
            self.descents.push(DescentEntry {
                name: name.to_string(),
                canonical: pattern.canonical.clone(),
                segments,
            });
        }
        self.by_name.insert(name.to_string(), pattern.clone());
    }

    fn on_remove(&mut self, name: &str, pattern: &PathPattern) {
        let keys = lineage_keys(&pattern.segments);
        self.root.remove(&keys, name);
        self.descents.retain(|entry| entry.name != name);
        self.by_name.remove(name);
        self.order.retain(|entry| entry != name);
    }

    fn self_entry(&self, pattern: &PathPattern) -> Option<String> {
        self.by_name
            .iter()
            .find(|(_, registered)| registered.canonical == pattern.canonical)
            .map(|(name, _)| name.clone())
    }

    fn ancestors(&self, pattern: &PathPattern) -> Vec<String> {
        let mut hits = self.ancestor_hits(pattern);
        hits.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.2.cmp(&b.2)));
        hits.into_iter().map(|(_, name, _)| name).collect()
    }

    fn descendants(&self, pattern: &PathPattern) -> Vec<String> {
        let mut hits = self.descendant_hits(pattern);
        hits.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.2.cmp(&b.2)));
        hits.into_iter().map(|(_, name, _)| name).collect()
    }

    fn parent(&self, pattern: &PathPattern) -> Option<String> {
        let mut hits = self.ancestor_hits(pattern);
        hits.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.2.cmp(&b.2)));
        hits.into_iter()
            .find(|(delta, _, _)| *delta == 1)
            .map(|(_, name, _)| name)
    }

    fn children(&self, pattern: &PathPattern) -> Vec<String> {
        let keys = lineage_keys(&pattern.segments);
        let (node, depth) = self.root.walk(&keys);
        let mut names: Vec<String> = Vec::new();
        if depth == keys.len() {
            for child in node.children.values() {
                if let Some(name) = &child.entry {
                    names.push(name.clone());
                }
            }
        }
        names.sort_by_key(|name| self.by_name[name].canonical.clone());
        names
    }

    fn relatives(&self, pattern: &PathPattern) -> Vec<String> {
        let keys = lineage_keys(&pattern.segments);
        let mut names: Vec<String> = Vec::new();
        if keys.len() >= 2 {
            let (parent_node, parent_depth) = self.root.walk(&keys[..keys.len() - 1]);
            if parent_depth == keys.len() - 1 {
                let self_edge = &keys[keys.len() - 1];
                for (edge, child) in &parent_node.children {
                    if edge == self_edge {
                        continue;
                    }
                    if let Some(name) = &child.entry {
                        names.push(name.clone());
                    }
                }
            }
        }
        names.sort_by_key(|name| self.by_name[name].canonical.clone());
        names
    }

    fn find(&self, pattern: &PathPattern, config: &FindConfig) -> Vec<String> {
        let mut hits: Vec<(usize, String, String)> = Vec::new();
        if config.include_self {
            if let Some(name) = self.self_entry(pattern) {
                hits.push((0, name.clone(), self.by_name[&name].canonical.clone()));
            }
            // descent patterns that match the query path itself also count as self
            let flat = pattern.flat();
            let hay: Vec<&PathSegment> = flat.iter().skip(1).copied().collect();
            for descent in &self.descents {
                if let Some(consumed) = subsequence_end(&descent.segments, &hay) {
                    if flat.len().saturating_sub(consumed + 1) == 0 {
                        hits.push((0, descent.name.clone(), descent.canonical.clone()));
                    }
                }
            }
        }
        match config.direction {
            Direction::Up => hits.extend(self.ancestor_hits(pattern)),
            Direction::Down => hits.extend(self.descendant_hits(pattern)),
            Direction::Both => {
                hits.extend(self.ancestor_hits(pattern));
                hits.extend(self.descendant_hits(pattern));
            }
        }
        if let Some(max_depth) = config.max_depth {
            hits.retain(|(delta, _, _)| *delta <= max_depth);
        }
        hits.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.2.cmp(&b.2)));
        hits.into_iter().map(|(_, name, _)| name).collect()
    }

    fn matching(&self, path: &RecursiveDescentSegments) -> Vec<MatchHit> {
        let mut hits: Vec<MatchHit> = Vec::new();
        for name in &self.order {
            let pattern = &self.by_name[name];
            if let Some(score) = score_pattern(pattern, path) {
                hits.push(MatchHit {
                    name: name.clone(),
                    score,
                    extend: EntityMap::new(),
                });
            }
        }
        hits.sort_by_key(|hit| std::cmp::Reverse(hit.score));
        hits
    }

    fn tree(&self) -> LineageNode {
        self.root.snapshot("")
    }

    fn linear(&self) -> Vec<String> {
        let mut out = Vec::new();
        self.root.collect_linear(&mut out);
        out
    }
}

impl TrieLineageIndex {
    pub fn new() -> Self {
        TrieLineageIndex::default()
    }

    /// Ancestor hits as (delta, name, canonical), shared by `ancestors` and
    /// `find`.
    fn ancestor_hits(&self, pattern: &PathPattern) -> Vec<(usize, String, String)> {
        let keys = lineage_keys(&pattern.segments);
        let mut hits: Vec<(usize, String, String)> = Vec::new();
        let mut node = &self.root;
        for depth in 1..keys.len() {
            let Some(child) = node.children.get(&keys[depth - 1]) else {
                break;
            };
            if let Some(name) = &child.entry {
                let canonical = self.by_name[name].canonical.clone();
                hits.push((keys.len() - depth, name.clone(), canonical));
            }
            node = child;
        }
        let flat = pattern.flat();
        let hay: Vec<&PathSegment> = flat.iter().skip(1).copied().collect();
        for descent in &self.descents {
            if let Some(consumed) = subsequence_end(&descent.segments, &hay) {
                let effective_len = consumed + 1;
                let delta = flat.len().saturating_sub(effective_len);
                if delta >= 1 {
                    hits.push((delta, descent.name.clone(), descent.canonical.clone()));
                }
            }
        }
        hits
    }

    /// Descendant hits as (delta, name, canonical), shared by `descendants`
    /// and `find`.
    fn descendant_hits(&self, pattern: &PathPattern) -> Vec<(usize, String, String)> {
        let keys = lineage_keys(&pattern.segments);
        let mut hits: Vec<(usize, String, String)> = Vec::new();
        let (node, depth) = self.root.walk(&keys);
        if depth == keys.len() {
            self.collect_subtree(node, depth, keys.len(), &mut hits);
        }
        hits
    }

    /// DFS collect of the subtree entries with their distance from `base`.
    fn collect_subtree(
        &self,
        node: &TrieNode,
        depth: usize,
        base: usize,
        hits: &mut Vec<(usize, String, String)>,
    ) {
        for child in node.children.values() {
            if let Some(name) = &child.entry {
                let canonical = self.by_name[name].canonical.clone();
                hits.push((depth + 1 - base, name.clone(), canonical));
            }
            self.collect_subtree(child, depth + 1, base, hits);
        }
    }
}

/// Subsequence match of `needle` against `hay` (wildcards in the needle match
/// any single hay element). Returns `Some(consumed)` — the number of hay
/// elements consumed up to and including the last matched one — or `None`.
fn subsequence_end(needle: &[PathSelector], hay: &[&PathSegment]) -> Option<usize> {
    let mut consumed = 0;
    let mut rest = hay.iter();
    for wanted in needle {
        loop {
            let candidate = rest.next()?;
            consumed += 1;
            if selector_matches(wanted, &candidate.selector) {
                break;
            }
        }
    }
    Some(consumed)
}
