//! Adapter suite for `src/adapters/composed_registry.rs`: the default
//! PathRegistry port implementation (entries vec + TrieLineageIndex wired
//! through the hooks) — entry behavior AND lineage through the port
//! (ADR 0004/0009).

use crate::common::{p_a, p_a_b, p_a_b_c, p_a_x, p_a_z, p_root};
use dyn_rt_jsonpath::adapters::ComposedPathRegistry;
use dyn_rt_jsonpath::domain::{Direction, FindConfig, PathRegistry, SetMode};
use dyn_rt_test_support::{TestReport, new_test_title};

/// The standard fixture registry: $, $.a, $.a.b, $.a.b.c, $.a.x (insertion order).
fn fixture_registry() -> ComposedPathRegistry<i32> {
    let mut registry = ComposedPathRegistry::new();
    registry
        .set("root", p_root(), 0, SetMode::FailIfExists)
        .unwrap();
    registry.set("a", p_a(), 1, SetMode::FailIfExists).unwrap();
    registry
        .set("ab", p_a_b(), 2, SetMode::FailIfExists)
        .unwrap();
    registry
        .set("abc", p_a_b_c(), 3, SetMode::FailIfExists)
        .unwrap();
    registry
        .set("ax", p_a_x(), 4, SetMode::FailIfExists)
        .unwrap();
    registry
}

struct RegistryProbe {
    error: Option<String>,
    names: Vec<String>,
    value: Option<i32>,
    canonical: Option<String>,
    len: usize,
    ancestors: Vec<String>,
    parent: Option<String>,
    children: Vec<String>,
}

impl RegistryProbe {
    fn empty() -> Self {
        RegistryProbe {
            error: None,
            names: Vec::new(),
            value: None,
            canonical: None,
            len: 0,
            ancestors: Vec::new(),
            parent: None,
            children: Vec::new(),
        }
    }
}

struct RegistryCase {
    test_title: Option<String>,
    run: fn() -> RegistryProbe,
    expected: RegistryProbe,
}

#[test]
fn composed_registry_cases() {
    let test_data: Vec<RegistryCase> = vec![
        RegistryCase {
            test_title: Some("set/get roundtrip keeps insertion order".to_string()),
            run: || {
                let registry = fixture_registry();
                RegistryProbe {
                    names: registry.names().iter().map(|s| s.to_string()).collect(),
                    value: registry.get("ab").map(|e| e.value),
                    len: registry.len(),
                    ..RegistryProbe::empty()
                }
            },
            expected: RegistryProbe {
                names: vec!["root".into(), "a".into(), "ab".into(), "abc".into(), "ax".into()],
                value: Some(2),
                len: 5,
                ..RegistryProbe::empty()
            },
        },
        RegistryCase {
            test_title: Some("FailIfExists on a duplicate name errors; Override replaces in place".to_string()),
            run: || {
                let mut registry = fixture_registry();
                let fail = registry.set("ab", p_a_b(), 99, SetMode::FailIfExists);
                let over = registry.set("ab", p_a_b(), 99, SetMode::Override);
                RegistryProbe {
                    error: fail.err().map(|e| e.to_string()),
                    names: registry.names().iter().map(|s| s.to_string()).collect(),
                    value: over.ok().and(registry.get("ab").map(|e| e.value)),
                    len: registry.len(),
                    ..RegistryProbe::empty()
                }
            },
            expected: RegistryProbe {
                error: Some("path registry entry already exists: ab".to_string()),
                names: vec!["root".into(), "a".into(), "ab".into(), "abc".into(), "ax".into()],
                value: Some(99),
                len: 5,
                ..RegistryProbe::empty()
            },
        },
        RegistryCase {
            test_title: Some("a canonical path owned by another name is always an error".to_string()),
            run: || {
                let mut registry = fixture_registry();
                let outcome = registry.set("alias", p_a_b(), 9, SetMode::Override);
                RegistryProbe {
                    error: outcome.err().map(|e| e.to_string()),
                    ..RegistryProbe::empty()
                }
            },
            expected: RegistryProbe {
                error: Some(
                    "path registry entry already exists: canonical path $.a.b is already registered as \"ab\""
                        .to_string(),
                ),
                ..RegistryProbe::empty()
            },
        },
        RegistryCase {
            test_title: Some("find_canonical resolves by canonical path; remove prunes registry AND index".to_string()),
            run: || {
                let mut registry = fixture_registry();
                let canonical = registry.find_canonical("$.a.b").map(|e| e.name.clone());
                registry.remove("ax");
                let children_of_a: Vec<String> = registry
                    .lineage()
                    .children(&p_a())
                    .into_iter()
                    .collect();
                RegistryProbe {
                    canonical,
                    names: registry.names().iter().map(|s| s.to_string()).collect(),
                    len: registry.len(),
                    ..RegistryProbe::empty()
                }
                .with_children(children_of_a)
            },
            expected: RegistryProbe {
                canonical: Some("ab".to_string()),
                names: vec!["root".into(), "a".into(), "ab".into(), "abc".into()],
                len: 4,
                children: vec!["ab".into()],
                ..RegistryProbe::empty()
            },
        },
        RegistryCase {
            test_title: Some("lineage is exposed through the port, nearest first".to_string()),
            run: || {
                let registry = fixture_registry();
                let lineage = registry.lineage();
                RegistryProbe {
                    ancestors: lineage.ancestors(&p_a_b_c()),
                    parent: lineage.parent(&p_a_b_c()),
                    ..RegistryProbe::empty()
                }
            },
            expected: RegistryProbe {
                ancestors: vec!["ab".into(), "a".into(), "root".into()],
                parent: Some("ab".into()),
                ..RegistryProbe::empty()
            },
        },
        RegistryCase {
            test_title: Some("Override with a changed canonical path re-keys the index (remove+set)".to_string()),
            run: || {
                let mut registry = fixture_registry();
                registry.set("ab", p_a_z(), 7, SetMode::Override).unwrap();
                let lineage = registry.lineage();
                let up_from_az: Vec<String> = lineage.find(&p_a_z(), &FindConfig::new(Direction::Up));
                RegistryProbe {
                    value: registry.get("ab").map(|e| e.value),
                    ancestors: up_from_az,
                    ..RegistryProbe::empty()
                }
            },
            expected: RegistryProbe {
                value: Some(7),
                // "ab" now points at $.a.z: find(Up) from $.a.z = self, a, root
                ancestors: vec!["ab".into(), "a".into(), "root".into()],
                ..RegistryProbe::empty()
            },
        },
    ];

    let mut report = TestReport::new(
        "composed_registry_cases",
        "Adapter suite for src/adapters/composed_registry.rs: ComposedPathRegistry port behavior + lineage via the port",
    );
    for case in &test_data {
        let title = new_test_title!(case.test_title.clone());
        report.begin_case(title.clone());
        let probe = (case.run)();
        let want = &case.expected;
        for (field, got, expected) in [
            ("names", &probe.names, &want.names),
            ("ancestors", &probe.ancestors, &want.ancestors),
            ("children", &probe.children, &want.children),
        ] {
            if got != expected {
                report.fail_case(format!("{field}: expected {expected:?}, got {got:?}"));
            }
        }
        for (field, got, expected) in [
            ("error", &probe.error, &want.error),
            ("canonical", &probe.canonical, &want.canonical),
            ("parent", &probe.parent, &want.parent),
        ] {
            if got != expected {
                report.fail_case(format!("{field}: expected {expected:?}, got {got:?}"));
            }
        }
        if probe.value != want.value {
            report.fail_case(format!(
                "value: expected {:?}, got {:?}",
                want.value, probe.value
            ));
        }
        if probe.len != want.len {
            report.fail_case(format!("len: expected {}, got {}", want.len, probe.len));
        }
    }
    report.finish();
}

impl RegistryProbe {
    fn with_children(mut self, children: Vec<String>) -> Self {
        self.children = children;
        self
    }
}
