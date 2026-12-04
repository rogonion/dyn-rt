//! Application suite for `src/application/registry.rs`: register_path —
//! parse-time registration into a PathRegistry (ADR 0004/0009).

use dyn_rt_jsonpath::adapters::ComposedPathRegistry;
use dyn_rt_jsonpath::domain::{PathRegistry, SetMode};
use dyn_rt_jsonpath::{RegexPathTokenizer, register_path};
use dyn_rt_test_support::{TestReport, new_test_title};

struct RegisterOutcome {
    error: Option<String>,
    names: Vec<String>,
    canonical: Option<String>,
}

struct RegisterCase {
    test_title: Option<String>,
    run: fn() -> RegisterOutcome,
    expected_error_contains: Option<String>,
    expected_names: Vec<&'static str>,
    expected_canonical: Option<&'static str>,
}

#[test]
fn register_path_cases() {
    let test_data: Vec<RegisterCase> = vec![
        RegisterCase {
            test_title: Some("register_path parses and stores the canonical pattern".to_string()),
            run: || {
                let mut registry: ComposedPathRegistry<i32> = ComposedPathRegistry::new();
                let outcome = register_path(
                    &RegexPathTokenizer,
                    &mut registry,
                    "ab",
                    "$['a'].b",
                    7,
                    SetMode::FailIfExists,
                );
                RegisterOutcome {
                    error: outcome.err().map(|e| e.to_string()),
                    names: registry.names().iter().map(|s| s.to_string()).collect(),
                    canonical: registry.get("ab").map(|e| e.pattern.canonical.clone()),
                }
            },
            expected_error_contains: None,
            expected_names: vec!["ab"],
            expected_canonical: Some("$.a.b"),
        },
        RegisterCase {
            test_title: Some(
                "equivalent spellings share one canonical path (alias is an error)".to_string(),
            ),
            run: || {
                let mut registry: ComposedPathRegistry<i32> = ComposedPathRegistry::new();
                register_path(
                    &RegexPathTokenizer,
                    &mut registry,
                    "one",
                    "$.a.b",
                    1,
                    SetMode::FailIfExists,
                )
                .unwrap();
                let outcome = register_path(
                    &RegexPathTokenizer,
                    &mut registry,
                    "two",
                    "$['a']['b']",
                    2,
                    SetMode::FailIfExists,
                );
                RegisterOutcome {
                    error: outcome.err().map(|e| e.to_string()),
                    names: registry.names().iter().map(|s| s.to_string()).collect(),
                    canonical: None,
                }
            },
            expected_error_contains: Some("already exists".to_string()),
            expected_names: vec!["one"],
            expected_canonical: None,
        },
        RegisterCase {
            test_title: Some("a path without a root is invalid at registration".to_string()),
            run: || {
                let mut registry: ComposedPathRegistry<i32> = ComposedPathRegistry::new();
                let outcome = register_path(
                    &RegexPathTokenizer,
                    &mut registry,
                    "bad",
                    "a.b",
                    0,
                    SetMode::FailIfExists,
                );
                RegisterOutcome {
                    error: outcome.err().map(|e| e.to_string()),
                    names: Vec::new(),
                    canonical: None,
                }
            },
            expected_error_contains: Some("root".to_string()),
            expected_names: vec![],
            expected_canonical: None,
        },
        RegisterCase {
            test_title: Some(
                "filter selectors are unsupported and rejected at registration".to_string(),
            ),
            run: || {
                let mut registry: ComposedPathRegistry<i32> = ComposedPathRegistry::new();
                let outcome = register_path(
                    &RegexPathTokenizer,
                    &mut registry,
                    "filter",
                    "$.a[?(@.x > 1)]",
                    0,
                    SetMode::FailIfExists,
                );
                RegisterOutcome {
                    error: outcome.err().map(|e| e.to_string()),
                    names: Vec::new(),
                    canonical: None,
                }
            },
            expected_error_contains: Some("filter".to_string()),
            expected_names: vec![],
            expected_canonical: None,
        },
    ];

    let mut report = TestReport::new(
        "register_path_cases",
        "Application suite for src/application/registry.rs register_path: parse+canonicalize+set into PathRegistry",
    );
    for case in &test_data {
        let title = new_test_title!(case.test_title.clone());
        report.begin_case(title.clone());
        let outcome = (case.run)();
        match (&outcome.error, &case.expected_error_contains) {
            (Some(err), Some(want)) => {
                if !err.contains(want.as_str()) {
                    report.fail_case(format!("error: expected to contain {want:?}, got {err}"));
                }
            }
            (Some(err), None) => report.fail_case(format!("unexpected error: {err}")),
            (None, Some(want)) => {
                report.fail_case(format!("expected error containing {want:?}, got Ok"))
            }
            (None, None) => {}
        }
        let names: Vec<&str> = outcome.names.iter().map(|s| s.as_str()).collect();
        if names != case.expected_names {
            report.fail_case(format!(
                "names: expected {:?}, got {:?}",
                case.expected_names, names
            ));
        }
        if let Some(want) = case.expected_canonical {
            if outcome.canonical.as_deref() != Some(want) {
                report.fail_case(format!(
                    "canonical: expected {want:?}, got {:?}",
                    outcome.canonical
                ));
            }
        }
    }
    report.finish();
}
