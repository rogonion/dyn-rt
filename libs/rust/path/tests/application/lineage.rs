//! Application suite for `src/application/lineage.rs`: driving a
//! LineageIndex through set_with_lineage/remove_with_lineage and resolving
//! name-based query results back to entries (ADR 0004/0009).

use crate::common::{c_a_b, p_a, p_a_b, p_a_b_c, p_root};
use dyn_rt_path::adapters::TrieLineageIndex;
use dyn_rt_path::application::{
    lineage_ancestors, lineage_matching, lineage_self, remove_with_lineage, set_with_lineage,
};
use dyn_rt_path::domain::{LineageIndex, PathRegistry, SetMode};
use dyn_rt_test_support::{TestReport, new_test_title};

struct AppProbe {
    hook_log: Vec<String>,
    names: Vec<String>,
    ancestors: Vec<String>,
    self_hit: Option<String>,
    matched: Vec<String>,
    values: Vec<i32>,
}

struct AppCase {
    test_title: Option<String>,
    run: fn() -> AppProbe,
    expected: AppProbe,
}

impl AppProbe {
    fn empty() -> Self {
        AppProbe {
            hook_log: Vec::new(),
            names: Vec::new(),
            ancestors: Vec::new(),
            self_hit: None,
            matched: Vec::new(),
            values: Vec::new(),
        }
    }
}

/// A LineageIndex that records hook calls and otherwise behaves like the trie.
struct RecordingIndex {
    inner: TrieLineageIndex,
    log: Vec<String>,
}

impl LineageIndex for RecordingIndex {
    fn on_set(&mut self, name: &str, pattern: &dyn_rt_path::domain::PathPattern) {
        self.log.push(format!("set:{name}:{}", pattern.canonical));
        self.inner.on_set(name, pattern);
    }
    fn on_remove(&mut self, name: &str, pattern: &dyn_rt_path::domain::PathPattern) {
        self.log
            .push(format!("remove:{name}:{}", pattern.canonical));
        self.inner.on_remove(name, pattern);
    }
    fn self_entry(&self, pattern: &dyn_rt_path::domain::PathPattern) -> Option<String> {
        self.inner.self_entry(pattern)
    }
    fn ancestors(&self, pattern: &dyn_rt_path::domain::PathPattern) -> Vec<String> {
        self.inner.ancestors(pattern)
    }
    fn descendants(&self, pattern: &dyn_rt_path::domain::PathPattern) -> Vec<String> {
        self.inner.descendants(pattern)
    }
    fn parent(&self, pattern: &dyn_rt_path::domain::PathPattern) -> Option<String> {
        self.inner.parent(pattern)
    }
    fn children(&self, pattern: &dyn_rt_path::domain::PathPattern) -> Vec<String> {
        self.inner.children(pattern)
    }
    fn relatives(&self, pattern: &dyn_rt_path::domain::PathPattern) -> Vec<String> {
        self.inner.relatives(pattern)
    }
    fn find(
        &self,
        pattern: &dyn_rt_path::domain::PathPattern,
        config: &dyn_rt_path::domain::FindConfig,
    ) -> Vec<String> {
        self.inner.find(pattern, config)
    }
    fn matching(
        &self,
        path: &dyn_rt_path::domain::RecursiveDescentSegments,
    ) -> Vec<dyn_rt_path::domain::MatchHit> {
        self.inner.matching(path)
    }
    fn tree(&self) -> dyn_rt_path::domain::LineageNode {
        self.inner.tree()
    }
    fn linear(&self) -> Vec<String> {
        self.inner.linear()
    }
}

#[test]
fn application_lineage_cases() {
    let test_data: Vec<AppCase> = vec![
        AppCase {
            test_title: Some(
                "set_with_lineage notifies on_set; Override with changed canonical is remove+set"
                    .to_string(),
            ),
            run: || {
                let mut registry = PathRegistry::new();
                let mut index = RecordingIndex {
                    inner: TrieLineageIndex::new(),
                    log: Vec::new(),
                };
                set_with_lineage(
                    &mut registry,
                    &mut index,
                    "ab",
                    p_a_b(),
                    2,
                    SetMode::FailIfExists,
                )
                .unwrap();
                // same canonical override: plain on_set refresh, no remove
                set_with_lineage(
                    &mut registry,
                    &mut index,
                    "ab",
                    p_a_b(),
                    99,
                    SetMode::Override,
                )
                .unwrap();
                // changed canonical: on_remove(old) + on_set(new)
                set_with_lineage(
                    &mut registry,
                    &mut index,
                    "ab",
                    p_a_b_c(),
                    3,
                    SetMode::Override,
                )
                .unwrap();
                AppProbe {
                    hook_log: index.log.clone(),
                    names: registry.names().iter().map(|s| s.to_string()).collect(),
                    values: vec![registry.get("ab").map(|e| e.value).unwrap()],
                    ..AppProbe::empty()
                }
            },
            expected: AppProbe {
                hook_log: vec![
                    "set:ab:$.a.b".to_string(),
                    "set:ab:$.a.b".to_string(),
                    "remove:ab:$.a.b".to_string(),
                    "set:ab:$.a.b.c".to_string(),
                ],
                names: vec!["ab".into()],
                values: vec![3],
                ..AppProbe::empty()
            },
        },
        AppCase {
            test_title: Some(
                "remove_with_lineage notifies on_remove and prunes the index".to_string(),
            ),
            run: || {
                let mut registry: PathRegistry<i32> = PathRegistry::new();
                let mut index = RecordingIndex {
                    inner: TrieLineageIndex::new(),
                    log: Vec::new(),
                };
                set_with_lineage(
                    &mut registry,
                    &mut index,
                    "root",
                    p_root(),
                    0,
                    SetMode::FailIfExists,
                )
                .unwrap();
                set_with_lineage(
                    &mut registry,
                    &mut index,
                    "a",
                    p_a(),
                    1,
                    SetMode::FailIfExists,
                )
                .unwrap();
                set_with_lineage(
                    &mut registry,
                    &mut index,
                    "ab",
                    p_a_b(),
                    2,
                    SetMode::FailIfExists,
                )
                .unwrap();
                remove_with_lineage(&mut registry, &mut index, "ab");
                AppProbe {
                    hook_log: index.log.clone(),
                    names: registry.names().iter().map(|s| s.to_string()).collect(),
                    ancestors: index.ancestors(&p_a_b_c()),
                    ..AppProbe::empty()
                }
            },
            expected: AppProbe {
                hook_log: vec![
                    "set:root:$".to_string(),
                    "set:a:$.a".to_string(),
                    "set:ab:$.a.b".to_string(),
                    "remove:ab:$.a.b".to_string(),
                ],
                names: vec!["root".into(), "a".into()],
                // ab pruned: only root and a remain as ancestors of $.a.b.c
                ancestors: vec!["a".into(), "root".into()],
                ..AppProbe::empty()
            },
        },
        AppCase {
            test_title: Some(
                "lineage query helpers resolve names back to entries (values intact)".to_string(),
            ),
            run: || {
                let mut registry: PathRegistry<i32> = PathRegistry::new();
                let mut index = TrieLineageIndex::new();
                set_with_lineage(
                    &mut registry,
                    &mut index,
                    "root",
                    p_root(),
                    0,
                    SetMode::FailIfExists,
                )
                .unwrap();
                set_with_lineage(
                    &mut registry,
                    &mut index,
                    "ab",
                    p_a_b(),
                    2,
                    SetMode::FailIfExists,
                )
                .unwrap();
                AppProbe {
                    self_hit: lineage_self(&registry, &index, &p_a_b()).map(|e| e.name.clone()),
                    ancestors: lineage_ancestors(&registry, &index, &p_a_b_c())
                        .iter()
                        .map(|e| e.name.clone())
                        .collect(),
                    matched: lineage_matching(&registry, &index, &c_a_b())
                        .iter()
                        .map(|(e, _)| e.name.clone())
                        .collect(),
                    values: lineage_ancestors(&registry, &index, &p_a_b_c())
                        .iter()
                        .map(|e| e.value)
                        .collect(),
                    ..AppProbe::empty()
                }
            },
            expected: AppProbe {
                self_hit: Some("ab".to_string()),
                ancestors: vec!["ab".into(), "root".into()],
                matched: vec!["ab".into(), "root".into()],
                values: vec![2, 0],
                ..AppProbe::empty()
            },
        },
    ];

    let mut report = TestReport::new(
        "application_lineage_cases",
        "Application suite for src/application/lineage.rs: set_with_lineage/remove_with_lineage hooks + entry resolution",
    );
    for case in &test_data {
        let title = new_test_title!(case.test_title.clone());
        report.begin_case(title.clone());
        let probe = (case.run)();
        let want = &case.expected;
        for (field, got, expected) in [
            ("hook_log", &probe.hook_log, &want.hook_log),
            ("names", &probe.names, &want.names),
            ("ancestors", &probe.ancestors, &want.ancestors),
            ("matched", &probe.matched, &want.matched),
        ] {
            if got != expected {
                report.fail_case(format!("{field}: expected {expected:?}, got {got:?}"));
            }
        }
        if probe.values != want.values {
            report.fail_case(format!(
                "values: expected {:?}, got {:?}",
                want.values, probe.values
            ));
        }
        if probe.self_hit != want.self_hit {
            report.fail_case(format!(
                "self_hit: expected {:?}, got {:?}",
                want.self_hit, probe.self_hit
            ));
        }
    }
    report.finish();
}
