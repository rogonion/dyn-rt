//! Adapter suite for `src/adapters/lineage_trie.rs`: the default
//! `LineageIndex` — segment trie (exact lineage, nearest first) plus the
//! recursive-descent index (subsequence matching), score matching, and the
//! tree/linear snapshots (ADR 0004/0009).

use crate::common::{
    c_b_c, c_store_book_0_price, p_a, p_a_b, p_a_b_c, p_a_x, p_b_c, p_b_wild, p_desc_b,
    p_desc_book, p_desc_book_price, p_root, p_root_wild, p_store_book,
};
use dyn_rt_path::adapters::TrieLineageIndex;
use dyn_rt_path::application::{
    lineage_ancestors, lineage_children, lineage_descendants, lineage_find, lineage_matching,
    lineage_parent, lineage_relatives, remove_with_lineage, set_with_lineage,
};
use dyn_rt_path::domain::{Direction, FindConfig, LineageIndex, PathRegistry, SetMode};
use dyn_rt_test_support::{TestReport, new_test_title};

/// Fixture: registry + index kept in sync through the application helpers.
/// Entries: $, $.a, $.a.b, $.a.b.c, $.a.x (insertion order).
fn fixture() -> (PathRegistry<i32>, TrieLineageIndex) {
    let mut registry = PathRegistry::new();
    let mut index = TrieLineageIndex::new();
    for (name, pat, value) in [
        ("root", p_root(), 0),
        ("a", p_a(), 1),
        ("ab", p_a_b(), 2),
        ("abc", p_a_b_c(), 3),
        ("ax", p_a_x(), 4),
    ] {
        set_with_lineage(
            &mut registry,
            &mut index,
            name,
            pat,
            value,
            SetMode::FailIfExists,
        )
        .unwrap();
    }
    (registry, index)
}

struct LineageProbe {
    ancestors: Vec<String>,
    descendants: Vec<String>,
    parent: Option<String>,
    children: Vec<String>,
    relatives: Vec<String>,
    found: Vec<String>,
    both: Vec<String>,
    matched: Vec<String>,
    linear: Vec<String>,
    tree_edges: Vec<String>,
}

impl LineageProbe {
    fn empty() -> Self {
        LineageProbe {
            ancestors: Vec::new(),
            descendants: Vec::new(),
            parent: None,
            children: Vec::new(),
            relatives: Vec::new(),
            found: Vec::new(),
            both: Vec::new(),
            matched: Vec::new(),
            linear: Vec::new(),
            tree_edges: Vec::new(),
        }
    }
}

struct LineageCase {
    test_title: Option<String>,
    run: fn() -> LineageProbe,
    expected: LineageProbe,
}

/// DFS pre-order collect of the snapshot's edge labels (virtual root skipped).
fn tree_edge_list(node: &dyn_rt_path::domain::LineageNode, out: &mut Vec<String>) {
    if !node.edge.is_empty() {
        out.push(node.edge.clone());
    }
    for child in &node.children {
        tree_edge_list(child, out);
    }
}

#[test]
fn trie_lineage_cases() {
    let test_data: Vec<LineageCase> = vec![
        LineageCase {
            test_title: Some("lineage queries answer nearest-first, not insertion order".to_string()),
            run: || {
                let (registry, index) = fixture();
                LineageProbe {
                    ancestors: lineage_ancestors(&registry, &index, &p_a_b_c())
                        .iter()
                        .map(|e| e.name.clone())
                        .collect(),
                    descendants: lineage_descendants(&registry, &index, &p_a())
                        .iter()
                        .map(|e| e.name.clone())
                        .collect(),
                    parent: lineage_parent(&registry, &index, &p_a_b_c()).map(|e| e.name.clone()),
                    children: lineage_children(&registry, &index, &p_a())
                        .iter()
                        .map(|e| e.name.clone())
                        .collect(),
                    relatives: lineage_relatives(&registry, &index, &p_a_b())
                        .iter()
                        .map(|e| e.name.clone())
                        .collect(),
                    ..LineageProbe::empty()
                }
            },
            expected: LineageProbe {
                // parent before grandparent before root; children before grandchildren
                ancestors: vec!["ab".into(), "a".into(), "root".into()],
                descendants: vec!["ab".into(), "ax".into(), "abc".into()],
                parent: Some("ab".into()),
                children: vec!["ab".into(), "ax".into()],
                relatives: vec!["ax".into()],
                ..LineageProbe::empty()
            },
        },
        LineageCase {
            test_title: Some("find honors direction/include_self/max_depth, still nearest first".to_string()),
            run: || {
                let (registry, index) = fixture();
                let up = lineage_find(&registry, &index, &p_a_b(), &FindConfig::new(Direction::Up));
                let down_no_self = lineage_find(
                    &registry,
                    &index,
                    &p_a(),
                    &FindConfig::new(Direction::Down).include_self(false),
                );
                let both_near = lineage_find(
                    &registry,
                    &index,
                    &p_a_b(),
                    &FindConfig::new(Direction::Both).include_self(true).max_depth(1),
                );
                LineageProbe {
                    found: up.iter().map(|e| e.name.clone()).collect(),
                    descendants: down_no_self.iter().map(|e| e.name.clone()).collect(),
                    ..LineageProbe::empty()
                }
                .with_both(both_near.iter().map(|e| e.name.clone()).collect())
            },
            expected: LineageProbe {
                found: vec!["ab".into(), "a".into(), "root".into()],
                descendants: vec!["ab".into(), "ax".into(), "abc".into()],
                both: vec!["ab".into(), "a".into(), "abc".into()],
                ..LineageProbe::empty()
            },
        },
        LineageCase {
            test_title: Some("descent index: $..book and $..book..price join the lineage of $.store.book[0].price".to_string()),
            run: || {
                let mut registry = PathRegistry::new();
                let mut index = TrieLineageIndex::new();
                for (name, pat) in [
                    ("root", p_root()),
                    ("book", p_store_book()),
                    ("descbook", p_desc_book()),
                    ("descprice", p_desc_book_price()),
                ] {
                    set_with_lineage(&mut registry, &mut index, name, pat, (), SetMode::FailIfExists).unwrap();
                }
                let query = dyn_rt_path::domain::PathPattern::new(c_store_book_0_price()).unwrap();
                let ancestors: Vec<String> = index.ancestors(&query);
                let both = index.find(&query, &FindConfig::new(Direction::Both));
                LineageProbe {
                    ancestors,
                    found: both,
                    ..LineageProbe::empty()
                }
            },
            expected: LineageProbe {
                // $..book matches at effective depth 3 (delta 2); $.store.book is also delta 2
                // (canonical tie-break: "$..book" < "$.store.book"); root last
                ancestors: vec!["descbook".into(), "book".into(), "root".into()],
                // with include_self, $..book..price (delta 0) joins as the self-level hit
                found: vec![
                    "descprice".into(),
                    "descbook".into(),
                    "book".into(),
                    "root".into(),
                ],
                ..LineageProbe::empty()
            },
        },
        LineageCase {
            test_title: Some("matching via the index: exact > wildcard > descent > root default".to_string()),
            run: || {
                let mut registry = PathRegistry::new();
                let mut index = TrieLineageIndex::new();
                for (name, pat) in [
                    ("bexact", p_b_c()),
                    ("bwild", p_b_wild()),
                    ("desc", p_desc_b()),
                    ("default", p_root_wild()),
                ] {
                    set_with_lineage(&mut registry, &mut index, name, pat, (), SetMode::FailIfExists).unwrap();
                }
                LineageProbe {
                    matched: lineage_matching(&registry, &index, &c_b_c())
                        .iter()
                        .map(|(e, _)| e.name.clone())
                        .collect(),
                    ..LineageProbe::empty()
                }
            },
            expected: LineageProbe {
                matched: vec!["bexact".into(), "bwild".into(), "desc".into(), "default".into()],
                ..LineageProbe::empty()
            },
        },
        LineageCase {
            test_title: Some("tree()/linear() snapshot the trie in DFS order; remove prunes it".to_string()),
            run: || {
                let (mut registry, mut index) = fixture();
                remove_with_lineage(&mut registry, &mut index, "ax");
                let linear = index.linear();
                let mut tree_edges = Vec::new();
                tree_edge_list(&index.tree(), &mut tree_edges);
                LineageProbe {
                    linear,
                    tree_edges,
                    children: index.children(&p_a()),
                    ..LineageProbe::empty()
                }
            },
            expected: LineageProbe {
                linear: vec!["root".into(), "a".into(), "ab".into(), "abc".into()],
                tree_edges: vec!["$".into(), "a".into(), "b".into(), "c".into()],
                children: vec!["ab".into()],
                ..LineageProbe::empty()
            },
        },
    ];

    let mut report = TestReport::new(
        "trie_lineage_cases",
        "Adapter suite for src/adapters/lineage_trie.rs: TrieLineageIndex relations/find/descent-index/matching/snapshots",
    );
    for case in &test_data {
        let title = new_test_title!(case.test_title.clone());
        report.begin_case(title.clone());
        let probe = (case.run)();
        let want = &case.expected;
        for (field, got, expected) in [
            ("ancestors", &probe.ancestors, &want.ancestors),
            ("descendants", &probe.descendants, &want.descendants),
            ("children", &probe.children, &want.children),
            ("relatives", &probe.relatives, &want.relatives),
            ("found", &probe.found, &want.found),
            ("matched", &probe.matched, &want.matched),
            ("linear", &probe.linear, &want.linear),
            ("tree_edges", &probe.tree_edges, &want.tree_edges),
        ] {
            if got != expected {
                report.fail_case(format!("{field}: expected {expected:?}, got {got:?}"));
            }
        }
        if probe.parent != want.parent {
            report.fail_case(format!(
                "parent: expected {:?}, got {:?}",
                want.parent, probe.parent
            ));
        }
        if probe.both != want.both {
            report.fail_case(format!(
                "both: expected {:?}, got {:?}",
                want.both, probe.both
            ));
        }
    }
    report.finish();
}

impl LineageProbe {
    fn with_both(mut self, both: Vec<String>) -> Self {
        self.both = both;
        self
    }
}
