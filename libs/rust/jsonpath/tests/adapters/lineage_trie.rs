//! Adapter suite for `src/adapters/lineage_trie.rs`: the default
//! `LineageIndex` — segment trie (exact lineage, nearest first) plus the
//! recursive-descent index (subsequence matching), score matching, and the
//! tree/linear snapshots — driven through a ComposedPathRegistry (ADR 0004/0009).

use crate::common::{
    c_b_c, c_store_book_0_price, p_a, p_a_b, p_a_b_c, p_a_x, p_b_c, p_b_wild, p_desc_b,
    p_desc_book, p_desc_book_price, p_root, p_root_wild, p_store_book,
};
use dyn_rt_jsonpath::adapters::ComposedPathRegistry;
use dyn_rt_jsonpath::domain::{Direction, FindConfig, PathPattern, PathRegistry, SetMode};
use dyn_rt_test_support::{TestReport, new_test_title};

/// Fixture: registry + index kept in sync by the adapter itself.
/// Entries: $, $.a, $.a.b, $.a.b.c, $.a.x (insertion order).
fn fixture() -> ComposedPathRegistry<()> {
    let mut registry = ComposedPathRegistry::new();
    for (name, pat) in [
        ("root", p_root()),
        ("a", p_a()),
        ("ab", p_a_b()),
        ("abc", p_a_b_c()),
        ("ax", p_a_x()),
    ] {
        registry.set(name, pat, (), SetMode::FailIfExists).unwrap();
    }
    registry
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

    fn with_both(mut self, both: Vec<String>) -> Self {
        self.both = both;
        self
    }
}

struct LineageCase {
    test_title: Option<String>,
    run: fn() -> LineageProbe,
    expected: LineageProbe,
}

/// DFS pre-order collect of the snapshot's edge labels (virtual root skipped).
fn tree_edge_list(node: &dyn_rt_jsonpath::domain::LineageNode, out: &mut Vec<String>) {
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
                let registry = fixture();
                let index = registry.lineage();
                LineageProbe {
                    ancestors: index.ancestors(&p_a_b_c()),
                    descendants: index.descendants(&p_a()),
                    parent: index.parent(&p_a_b_c()),
                    children: index.children(&p_a()),
                    relatives: index.relatives(&p_a_b()),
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
                let registry = fixture();
                let index = registry.lineage();
                let up = index.find(&p_a_b(), &FindConfig::new(Direction::Up));
                let down_no_self =
                    index.find(&p_a(), &FindConfig::new(Direction::Down).include_self(false));
                let both_near = index.find(
                    &p_a_b(),
                    &FindConfig::new(Direction::Both).include_self(true).max_depth(1),
                );
                LineageProbe {
                    found: up,
                    descendants: down_no_self,
                    ..LineageProbe::empty()
                }
                .with_both(both_near)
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
                let mut registry = ComposedPathRegistry::new();
                for (name, pat) in [
                    ("root", p_root()),
                    ("book", p_store_book()),
                    ("descbook", p_desc_book()),
                    ("descprice", p_desc_book_price()),
                ] {
                    registry.set(name, pat, (), SetMode::FailIfExists).unwrap();
                }
                let query = PathPattern::new(c_store_book_0_price()).unwrap();
                let index = registry.lineage();
                LineageProbe {
                    ancestors: index.ancestors(&query),
                    found: index.find(&query, &FindConfig::new(Direction::Both)),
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
            test_title: Some(
                "matching via the index: exact > wildcard > descent > root-level (least specific)"
                    .to_string(),
            ),
            run: || {
                let mut registry = ComposedPathRegistry::new();
                for (name, pat) in [
                    ("bexact", p_b_c()),
                    ("bwild", p_b_wild()),
                    ("desc", p_desc_b()),
                    ("default", p_root_wild()),
                ] {
                    registry.set(name, pat, (), SetMode::FailIfExists).unwrap();
                }
                LineageProbe {
                    matched: registry
                        .lineage()
                        .matching(&c_b_c())
                        .iter()
                        .map(|hit| hit.name.clone())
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
                let mut registry = fixture();
                registry.remove("ax");
                let index = registry.lineage();
                let mut tree_edges = Vec::new();
                tree_edge_list(&index.tree(), &mut tree_edges);
                LineageProbe {
                    linear: index.linear(),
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
            ("both", &probe.both, &want.both),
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
    }
    report.finish();
}
