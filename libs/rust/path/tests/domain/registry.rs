//! Domain suite for `src/domain/registry.rs`: PathRegistry set/get/modes,
//! canonical paths, kind-aware matching, relations, configured find
//! (ADR 0004/0009).

use dyn_rt_path::domain::{Direction, FindConfig, PathPattern, PathRegistry, SetMode, match_score};
use dyn_rt_path::{
    json_path_index_selector_segment, json_path_key_selector_segment, json_path_root_segment,
    json_path_wildcard_segment, new_recursive_descent_segment, new_recursive_descent_segments,
};
use dyn_rt_test_support::{TestReport, new_test_title};

fn pattern(segments: dyn_rt_path::domain::RecursiveDescentSegments) -> PathPattern {
    PathPattern::new(segments).expect("valid pattern")
}

fn p_root() -> PathPattern {
    pattern(new_recursive_descent_segments!(
        new_recursive_descent_segment!(json_path_root_segment!())
    ))
}

fn p_a() -> PathPattern {
    pattern(new_recursive_descent_segments!(
        new_recursive_descent_segment!(
            json_path_root_segment!(),
            json_path_key_selector_segment!("a")
        )
    ))
}

fn p_a_b() -> PathPattern {
    pattern(new_recursive_descent_segments!(
        new_recursive_descent_segment!(
            json_path_root_segment!(),
            json_path_key_selector_segment!("a"),
            json_path_key_selector_segment!("b")
        )
    ))
}

fn p_a_b_c() -> PathPattern {
    pattern(new_recursive_descent_segments!(
        new_recursive_descent_segment!(
            json_path_root_segment!(),
            json_path_key_selector_segment!("a"),
            json_path_key_selector_segment!("b"),
            json_path_key_selector_segment!("c")
        )
    ))
}

fn p_a_x() -> PathPattern {
    pattern(new_recursive_descent_segments!(
        new_recursive_descent_segment!(
            json_path_root_segment!(),
            json_path_key_selector_segment!("a"),
            json_path_key_selector_segment!("x")
        )
    ))
}

fn p_a_wild() -> PathPattern {
    pattern(new_recursive_descent_segments!(
        new_recursive_descent_segment!(
            json_path_root_segment!(),
            json_path_key_selector_segment!("a"),
            json_path_wildcard_segment!()
        )
    ))
}

fn p_a_index0() -> PathPattern {
    pattern(new_recursive_descent_segments!(
        new_recursive_descent_segment!(
            json_path_root_segment!(),
            json_path_key_selector_segment!("a"),
            json_path_index_selector_segment!(0)
        )
    ))
}

fn concrete(
    segments: dyn_rt_path::domain::RecursiveDescentSegments,
) -> dyn_rt_path::domain::RecursiveDescentSegments {
    segments
}

fn c_a_b() -> dyn_rt_path::domain::RecursiveDescentSegments {
    concrete(new_recursive_descent_segments!(
        new_recursive_descent_segment!(
            json_path_root_segment!(),
            json_path_key_selector_segment!("a"),
            json_path_key_selector_segment!("b")
        )
    ))
}

fn c_a_b_c() -> dyn_rt_path::domain::RecursiveDescentSegments {
    concrete(new_recursive_descent_segments!(
        new_recursive_descent_segment!(
            json_path_root_segment!(),
            json_path_key_selector_segment!("a"),
            json_path_key_selector_segment!("b"),
            json_path_key_selector_segment!("c")
        )
    ))
}

fn c_a_0() -> dyn_rt_path::domain::RecursiveDescentSegments {
    concrete(new_recursive_descent_segments!(
        new_recursive_descent_segment!(
            json_path_root_segment!(),
            json_path_key_selector_segment!("a"),
            json_path_index_selector_segment!(0)
        )
    ))
}

fn p_b_c() -> PathPattern {
    pattern(new_recursive_descent_segments!(
        new_recursive_descent_segment!(
            json_path_root_segment!(),
            json_path_key_selector_segment!("b"),
            json_path_key_selector_segment!("c")
        )
    ))
}

fn p_b_wild() -> PathPattern {
    pattern(new_recursive_descent_segments!(
        new_recursive_descent_segment!(
            json_path_root_segment!(),
            json_path_key_selector_segment!("b"),
            json_path_wildcard_segment!()
        )
    ))
}

fn p_desc_b() -> PathPattern {
    pattern(new_recursive_descent_segments!(
        new_recursive_descent_segment!(json_path_root_segment!()),
        new_recursive_descent_segment!(json_path_key_selector_segment!("b"))
    ))
}

fn p_root_wild() -> PathPattern {
    pattern(new_recursive_descent_segments!(
        new_recursive_descent_segment!(json_path_root_segment!(), json_path_wildcard_segment!())
    ))
}

fn p_desc_a_b() -> PathPattern {
    pattern(new_recursive_descent_segments!(
        new_recursive_descent_segment!(json_path_root_segment!()),
        new_recursive_descent_segment!(
            json_path_key_selector_segment!("a"),
            json_path_key_selector_segment!("b")
        )
    ))
}

fn p_desc_a_b_c() -> PathPattern {
    pattern(new_recursive_descent_segments!(
        new_recursive_descent_segment!(json_path_root_segment!()),
        new_recursive_descent_segment!(
            json_path_key_selector_segment!("a"),
            json_path_key_selector_segment!("b"),
            json_path_key_selector_segment!("c")
        )
    ))
}

fn c_b_c() -> dyn_rt_path::domain::RecursiveDescentSegments {
    concrete(new_recursive_descent_segments!(
        new_recursive_descent_segment!(
            json_path_root_segment!(),
            json_path_key_selector_segment!("b"),
            json_path_key_selector_segment!("c")
        )
    ))
}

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

type ScoreTuple = (usize, usize, usize);

struct RegistryProbe {
    error: Option<String>,
    names: Vec<String>,
    value: Option<i32>,
    matched: Vec<String>,
    found: Vec<String>,
    down: Vec<String>,
    both: Vec<String>,
    ancestors: Vec<String>,
    descendants: Vec<String>,
    parent: Option<String>,
    children: Vec<String>,
    relatives: Vec<String>,
    score: Option<ScoreTuple>,
    extra: (Option<ScoreTuple>, Option<ScoreTuple>),
    no_match: bool,
}

impl RegistryProbe {
    fn empty() -> Self {
        RegistryProbe {
            error: None,
            names: Vec::new(),
            value: None,
            matched: Vec::new(),
            found: Vec::new(),
            down: Vec::new(),
            both: Vec::new(),
            ancestors: Vec::new(),
            descendants: Vec::new(),
            parent: None,
            children: Vec::new(),
            relatives: Vec::new(),
            score: None,
            extra: (None, None),
            no_match: false,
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
                    ..RegistryProbe::empty()
                }
            },
            expected: RegistryProbe {
                names: vec!["root".into(), "a".into(), "ab".into(), "abc".into(), "ax".into()],
                value: Some(2),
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
                    ..RegistryProbe::empty()
                }
            },
            expected: RegistryProbe {
                error: Some("path registry entry already exists: ab".to_string()),
                names: vec!["root".into(), "a".into(), "ab".into(), "abc".into(), "ax".into()],
                value: Some(99),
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
            test_title: Some("kind-aware match: index pattern never matches a key, wildcard matches both".to_string()),
            run: || {
                let idx_vs_key = match_score(&p_a_index0(), &c_a_b());
                let wild_vs_key = match_score(&p_a_wild(), &c_a_b());
                let wild_vs_index = match_score(&p_a_wild(), &c_a_0());
                let idx_vs_idx = match_score(&p_a_index0(), &c_a_0());
                RegistryProbe {
                    no_match: idx_vs_key.is_none(),
                    score: wild_vs_key.map(|s| (s.literals, s.wildcards, s.pattern_len)),
                    extra: (
                        wild_vs_index.map(|s| (s.literals, s.wildcards, s.pattern_len)),
                        idx_vs_idx.map(|s| (s.literals, s.wildcards, s.pattern_len)),
                    ),
                    ..RegistryProbe::empty()
                }
            },
            expected: RegistryProbe {
                no_match: true,
                score: Some((2, 1, 3)),
                extra: (Some((2, 1, 3)), Some((3, 0, 3))),
                ..RegistryProbe::empty()
            },
        },
        RegistryCase {
            test_title: Some("matching() returns entries best-score-first (literal > wildcard > shorter)".to_string()),
            run: || {
                let mut registry = fixture_registry();
                registry.set("awild", p_a_wild(), 5, SetMode::FailIfExists).unwrap();
                let hits = registry.matching(&c_a_b_c());
                RegistryProbe {
                    matched: hits.iter().map(|(e, _)| e.name.clone()).collect(),
                    ..RegistryProbe::empty()
                }
            },
            expected: RegistryProbe {
                matched: vec!["abc".into(), "ab".into(), "a".into(), "awild".into(), "root".into()],
                ..RegistryProbe::empty()
            },
        },
        RegistryCase {
            test_title: Some("relations: ancestors/descendants/parent/children/relatives".to_string()),
            run: || {
                let registry = fixture_registry();
                RegistryProbe {
                    ancestors: registry.ancestors(&p_a_b_c()).iter().map(|e| e.name.clone()).collect(),
                    descendants: registry.descendants(&p_a()).iter().map(|e| e.name.clone()).collect(),
                    parent: registry.parent(&p_a_b_c()).map(|e| e.name.clone()),
                    children: registry.children(&p_a()).iter().map(|e| e.name.clone()).collect(),
                    relatives: registry.relatives(&p_a_b()).iter().map(|e| e.name.clone()).collect(),
                    ..RegistryProbe::empty()
                }
            },
            expected: RegistryProbe {
                // nearest first: parent before grandparent, children before grandchildren
                ancestors: vec!["ab".into(), "a".into(), "root".into()],
                descendants: vec!["ab".into(), "ax".into(), "abc".into()],
                parent: Some("ab".into()),
                children: vec!["ab".into(), "ax".into()],
                relatives: vec!["ax".into()],
                ..RegistryProbe::empty()
            },
        },
        RegistryCase {
            test_title: Some("find with direction/max_depth/include_self config".to_string()),
            run: || {
                let registry = fixture_registry();
                let up = registry.find(&p_a_b(), &FindConfig::new(Direction::Up));
                let down_no_self = registry
                    .find(&p_a(), &FindConfig::new(Direction::Down).include_self(false));
                let both_near = registry.find(
                    &p_a_b(),
                    &FindConfig::new(Direction::Both).include_self(true).max_depth(1),
                );
                RegistryProbe {
                    found: up.iter().map(|e| e.name.clone()).collect(),
                    down: down_no_self.iter().map(|e| e.name.clone()).collect(),
                    both: both_near.iter().map(|e| e.name.clone()).collect(),
                    ..RegistryProbe::empty()
                }
            },
            expected: RegistryProbe {
                found: vec!["ab".into(), "a".into(), "root".into()],
                down: vec!["ab".into(), "ax".into(), "abc".into()],
                both: vec!["ab".into(), "a".into(), "abc".into()],
                ..RegistryProbe::empty()
            },
        },
        RegistryCase {
            test_title: Some("matching() tiers: exact > wildcard > descent > root default".to_string()),
            run: || {
                let mut registry = fixture_registry();
                registry.set("bexact", p_b_c(), 10, SetMode::FailIfExists).unwrap();
                registry.set("bwild", p_b_wild(), 11, SetMode::FailIfExists).unwrap();
                registry.set("desc", p_desc_b(), 12, SetMode::FailIfExists).unwrap();
                registry.set("default", p_root_wild(), 13, SetMode::FailIfExists).unwrap();
                let hits = registry.matching(&c_b_c());
                RegistryProbe {
                    matched: hits.iter().map(|(e, _)| e.name.clone()).collect(),
                    ..RegistryProbe::empty()
                }
            },
            expected: RegistryProbe {
                // fixture's own `$` (root) is default-tier too, just above `$[*]`
                matched: vec![
                    "bexact".into(),
                    "bwild".into(),
                    "desc".into(),
                    "root".into(),
                    "default".into(),
                ],
                ..RegistryProbe::empty()
            },
        },
        RegistryCase {
            test_title: Some("descent breaks exact-path lineage but keeps its own; remove updates the trie".to_string()),
            run: || {
                let mut registry = fixture_registry();
                registry.set("descab", p_desc_a_b(), 20, SetMode::FailIfExists).unwrap();
                // `$..a.b.c` crosses a descent edge, so exact `$.a`/`$.a.b` are NOT
                // its ancestors — but `$..a.b` is (descent patterns have their own lineage)
                let desc_ancestors: Vec<String> =
                    registry.ancestors(&p_desc_a_b_c()).iter().map(|e| e.name.clone()).collect();
                // removing an entry prunes it from the lineage trie
                registry.remove("ax");
                let children_after_remove: Vec<String> =
                    registry.children(&p_a()).iter().map(|e| e.name.clone()).collect();
                RegistryProbe {
                    ancestors: desc_ancestors,
                    children: children_after_remove,
                    ..RegistryProbe::empty()
                }
            },
            expected: RegistryProbe {
                ancestors: vec!["descab".into(), "root".into()],
                children: vec!["ab".into()],
                ..RegistryProbe::empty()
            },
        },
    ];

    let mut report = TestReport::new(
        "path_registry_cases",
        "Domain suite for src/domain/registry.rs PathRegistry: set/modes, canonical paths, kind-aware match_score/matching, relations, find config",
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
        if probe.matched != want.matched {
            report.fail_case(format!(
                "matched: expected {:?}, got {:?}",
                want.matched, probe.matched
            ));
        }
        if probe.found != want.found {
            report.fail_case(format!(
                "found: expected {:?}, got {:?}",
                want.found, probe.found
            ));
        }
        if probe.ancestors != want.ancestors {
            report.fail_case(format!(
                "ancestors: expected {:?}, got {:?}",
                want.ancestors, probe.ancestors
            ));
        }
        if probe.descendants != want.descendants {
            report.fail_case(format!(
                "descendants: expected {:?}, got {:?}",
                want.descendants, probe.descendants
            ));
        }
        if probe.parent != want.parent {
            report.fail_case(format!(
                "parent: expected {:?}, got {:?}",
                want.parent, probe.parent
            ));
        }
        if probe.children != want.children {
            report.fail_case(format!(
                "children: expected {:?}, got {:?}",
                want.children, probe.children
            ));
        }
        if probe.relatives != want.relatives {
            report.fail_case(format!(
                "relatives: expected {:?}, got {:?}",
                want.relatives, probe.relatives
            ));
        }
        if probe.score != want.score {
            report.fail_case(format!(
                "score: expected {:?}, got {:?}",
                want.score, probe.score
            ));
        }
        if probe.no_match != want.no_match {
            report.fail_case(format!(
                "no_match: expected {}, got {}",
                want.no_match, probe.no_match
            ));
        }
        if probe.extra != want.extra {
            report.fail_case(format!(
                "extra: expected {:?}, got {:?}",
                want.extra, probe.extra
            ));
        }
        if probe.down != want.down {
            report.fail_case(format!(
                "down: expected {:?}, got {:?}",
                want.down, probe.down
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
