//! Domain suite for `src/domain/registry.rs`: PathRegistry is a named,
//! insertion-ordered store of canonical path patterns — entries only (ADR
//! 0004/0009). Lineage/score suites live in lineage.rs (domain) and
//! tests/adapters/lineage_trie.rs.

use crate::common::{p_a, p_a_b, p_a_b_c, p_a_x, p_root};
use dyn_rt_path::domain::{PathRegistry, SetMode};
use dyn_rt_test_support::{TestReport, new_test_title};

/// The standard fixture registry: $, $.a, $.a.b, $.a.b.c, $.a.x (insertion order).
fn fixture_registry() -> PathRegistry<i32> {
    let mut registry = PathRegistry::new();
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
}

impl RegistryProbe {
    fn empty() -> Self {
        RegistryProbe {
            error: None,
            names: Vec::new(),
            value: None,
            canonical: None,
            len: 0,
        }
    }
}

struct RegistryCase {
    test_title: Option<String>,
    run: fn() -> RegistryProbe,
    expected: RegistryProbe,
}

#[test]
fn path_registry_cases() {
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
            test_title: Some("find_canonical resolves by canonical path; remove takes the entry out".to_string()),
            run: || {
                let mut registry = fixture_registry();
                let canonical = registry.find_canonical("$.a.b").map(|e| e.name.clone());
                registry.remove("ax");
                RegistryProbe {
                    canonical,
                    names: registry.names().iter().map(|s| s.to_string()).collect(),
                    len: registry.len(),
                    ..RegistryProbe::empty()
                }
            },
            expected: RegistryProbe {
                canonical: Some("ab".to_string()),
                names: vec!["root".into(), "a".into(), "ab".into(), "abc".into()],
                len: 4,
                ..RegistryProbe::empty()
            },
        },
    ];

    let mut report = TestReport::new(
        "path_registry_cases",
        "Domain suite for src/domain/registry.rs PathRegistry: ordered entries, set/modes, canonical paths, remove",
    );
    for case in &test_data {
        let title = new_test_title!(case.test_title.clone());
        report.begin_case(title.clone());
        let probe = (case.run)();
        let want = &case.expected;
        if probe.error != want.error {
            report.fail_case(format!(
                "error: expected {:?}, got {:?}",
                want.error, probe.error
            ));
        }
        if probe.names != want.names {
            report.fail_case(format!(
                "names: expected {:?}, got {:?}",
                want.names, probe.names
            ));
        }
        if probe.value != want.value {
            report.fail_case(format!(
                "value: expected {:?}, got {:?}",
                want.value, probe.value
            ));
        }
        if probe.canonical != want.canonical {
            report.fail_case(format!(
                "canonical: expected {:?}, got {:?}",
                want.canonical, probe.canonical
            ));
        }
        if probe.len != want.len {
            report.fail_case(format!("len: expected {}, got {}", want.len, probe.len));
        }
    }
    report.finish();
}
