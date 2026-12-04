//! Adapter suite for `src/adapters/composed.rs` (ADR 0004/0009): the
//! `ComposedPathContentsService` end-to-end — register references at JSONPath
//! patterns, query them score-ordered via the `PathContentsService` default
//! methods, and `run_at` the best match through the runtime (fn kernel).

use dyn_rt_jsonpath::{RegexPathTokenizer, SetMode, parse_path};
use dyn_rt_jsonpath_notebook::adapters::composed::ComposedPathContentsService;
use dyn_rt_jsonpath_notebook::domain::PathContentsService;
use dyn_rt_notebook_runtime::adapters::block_on::block_on;
use dyn_rt_notebook_runtime::adapters::runtimes::{fn_inline, fn_ref, handler};
use dyn_rt_notebook_runtime::entity_map;
use dyn_rt_rust_fn::FnSource;
use dyn_rt_test_support::{TestReport, new_test_title};

fn normalize_kernel() -> FnSource {
    FnSource::new().register(
        "normalize",
        &["value"],
        handler(|_ctx, args| {
            Ok(entity_map! { "value" => args.get_i64("value").unwrap_or(0) * 100 })
        }),
    )
}

/// A registry with a book-price entry and an EXPLICIT default reference
/// (set via `set_default`, not via a `$` pattern — `$` is the root object,
/// not a "default" marker).
fn fixture_registry() -> ComposedPathContentsService {
    let mut nb =
        ComposedPathContentsService::new(normalize_kernel(), dyn_rt_rust_fn::FnKernel::new());
    nb.register_ref(
        "book-price",
        "$.store.book[*].price",
        fn_ref("normalize", entity_map! {}),
        SetMode::FailIfExists,
    )
    .expect("register book-price");
    nb.set_default(fn_ref("normalize", entity_map! {}));
    nb
}

fn path(src: &str) -> dyn_rt_jsonpath::RecursiveDescentSegments {
    parse_path(&RegexPathTokenizer, src)
}

/// What one case observes.
struct Probe {
    error: Option<String>,
    register_error: Option<String>,
    match_names: Vec<String>,
    best_name: Option<String>,
    value: Option<i64>,
}

fn empty_probe() -> Probe {
    Probe {
        error: None,
        register_error: None,
        match_names: Vec::new(),
        best_name: None,
        value: None,
    }
}

#[derive(Default)]
struct ProbeExpect {
    error_contains: Option<String>,
    register_error_contains: Option<String>,
    match_names: Option<Vec<String>>,
    best_name: Option<String>,
    value: Option<i64>,
}

fn check(report: &mut TestReport, probe: &Probe, want: &ProbeExpect) {
    match (&probe.error, &want.error_contains) {
        (Some(err), Some(w)) => {
            if !err.contains(w.as_str()) {
                report.fail_case(format!("error: expected to contain {w:?}, got {err}"));
            }
        }
        (Some(err), None) => report.fail_case(format!("unexpected error: {err}")),
        (None, Some(w)) => report.fail_case(format!("expected error containing {w:?}, got Ok")),
        (None, None) => {}
    }
    match (&probe.register_error, &want.register_error_contains) {
        (Some(err), Some(w)) => {
            if !err.contains(w.as_str()) {
                report.fail_case(format!(
                    "register error: expected to contain {w:?}, got {err}"
                ));
            }
        }
        (Some(err), None) => report.fail_case(format!("unexpected register error: {err}")),
        (None, Some(w)) => {
            report.fail_case(format!("expected register error containing {w:?}, got Ok"))
        }
        (None, None) => {}
    }
    if let Some(w) = &want.match_names {
        if &probe.match_names != w {
            report.fail_case(format!(
                "match names: expected {w:?}, got {:?}",
                probe.match_names
            ));
        }
    }
    if let Some(w) = &want.best_name {
        if probe.best_name.as_ref() != Some(w) {
            report.fail_case(format!(
                "best name: expected {w:?}, got {:?}",
                probe.best_name
            ));
        }
    }
    if let Some(w) = want.value {
        if probe.value != Some(w) {
            report.fail_case(format!("value: expected {w}, got {:?}", probe.value));
        }
    }
}

struct ComposedCase {
    test_title: Option<String>,
    run: fn() -> Probe,
    expected: ProbeExpect,
}

#[test]
fn composed_path_notebook_cases() {
    let test_data: Vec<ComposedCase> = vec![
        ComposedCase {
            test_title: Some(
                "references_at returns ALL pattern matches score-ordered (the explicit default is NOT among them)"
                    .to_string(),
            ),
            run: || {
                let nb = fixture_registry();
                let concrete = path("$.store.book[0].price");
                let hits = nb.references_at(&concrete);
                Probe {
                    match_names: hits.iter().map(|(entry, _)| entry.name.clone()).collect(),
                    ..empty_probe()
                }
            },
            expected: ProbeExpect {
                match_names: Some(vec!["book-price".to_string()]),
                ..ProbeExpect::default()
            },
        },
        ComposedCase {
            test_title: Some(
                "reference_at is the best pattern match; the explicit default_reference() slot is separate from any `$` pattern"
                    .to_string(),
            ),
            run: || {
                let nb = fixture_registry();
                let best = nb.reference_at(&path("$.store.book[0].price")).map(|e| e.name.clone());
                let other = nb.reference_at(&path("$.cart.total")).map(|e| e.name.clone());
                let default_is_ref = nb.default_reference().is_some_and(|r| r.get_str("fn") == Some("normalize"));
                Probe {
                    best_name: best,
                    match_names: vec![format!("other={}", other.unwrap_or("<none>".to_string())), format!("default={default_is_ref}")],
                    ..empty_probe()
                }
            },
            expected: ProbeExpect {
                best_name: Some("book-price".to_string()),
                match_names: Some(vec!["other=<none>".to_string(), "default=true".to_string()]),
                ..ProbeExpect::default()
            },
        },
        ComposedCase {
            test_title: Some(
                "run_at executes the best-matching reference through the runtime, with args embedded"
                    .to_string(),
            ),
            run: || {
                let nb = fixture_registry();
                let outcome = block_on(nb.run_at(&path("$.store.book[2].price"), Some(&entity_map! { "value" => 5i64 }), false));
                match outcome {
                    Ok(result) => Probe {
                        value: result.get_i64("value"),
                        ..empty_probe()
                    },
                    Err(err) => Probe {
                        error: Some(err.to_string()),
                        ..empty_probe()
                    },
                }
            },
            expected: ProbeExpect {
                value: Some(500),
                ..ProbeExpect::default()
            },
        },
        ComposedCase {
            test_title: Some(
                "run_at with include_default=true triggers the explicit default when no pattern matches"
                    .to_string(),
            ),
            run: || {
                let nb = fixture_registry();
                let outcome = block_on(nb.run_at(&path("$.cart.total"), Some(&entity_map! { "value" => 7i64 }), true));
                match outcome {
                    Ok(result) => Probe {
                        value: result.get_i64("value"),
                        ..empty_probe()
                    },
                    Err(err) => Probe {
                        error: Some(err.to_string()),
                        ..empty_probe()
                    },
                }
            },
            expected: ProbeExpect {
                value: Some(700),
                ..ProbeExpect::default()
            },
        },
        ComposedCase {
            test_title: Some(
                "run_at with include_default=false and no pattern match is a SourceError::NotFound (no implicit default from `$`)"
                    .to_string(),
            ),
            run: || {
                let nb = fixture_registry();
                let outcome = block_on(nb.run_at(&path("$.cart.total"), None, false));
                Probe {
                    error: outcome.err().map(|e| e.to_string()),
                    ..empty_probe()
                }
            },
            expected: ProbeExpect {
                error_contains: Some("source: reference not found: $.cart.total".to_string()),
                ..ProbeExpect::default()
            },
        },
        ComposedCase {
            test_title: Some(
                "an inline handler reference (handler embedded in the fn prop) runs end-to-end without a registry entry"
                    .to_string(),
            ),
            run: || {
                let nb = ComposedPathContentsService::new(normalize_kernel(), dyn_rt_rust_fn::FnKernel::new());
                nb.register_ref(
                    "inline",
                    "$.inline.x",
                    fn_inline(
                        handler(|_ctx, args| Ok(entity_map! { "value" => args.get_i64("n").unwrap_or(0) + 1 })),
                        entity_map! {},
                    ),
                    SetMode::FailIfExists,
                )
                .expect("register inline");
                let outcome = block_on(nb.run_at(&path("$.inline.x"), Some(&entity_map! { "n" => 41i64 }), false));
                match outcome {
                    Ok(result) => Probe {
                        value: result.get_i64("value"),
                        ..empty_probe()
                    },
                    Err(err) => Probe {
                        error: Some(err.to_string()),
                        ..empty_probe()
                    },
                }
            },
            expected: ProbeExpect {
                value: Some(42),
                ..ProbeExpect::default()
            },
        },
        ComposedCase {
            test_title: Some(
                "register_ref canonicalizes the path and a second name on the same canonical path is an error; Override replaces in place"
                    .to_string(),
            ),
            run: || {
                let nb = ComposedPathContentsService::new(normalize_kernel(), dyn_rt_rust_fn::FnKernel::new());
                nb.register_ref("a", "$['store']", fn_ref("normalize", entity_map! {}), SetMode::FailIfExists)
                    .expect("register a");
                let dup = nb.register_ref("b", "$.store", fn_ref("normalize", entity_map! {}), SetMode::FailIfExists);
                let overridden = nb.register_ref("a", "$.store", fn_ref("normalize", entity_map! {}), SetMode::Override);
                let mut names_joined = String::new();
                nb.with_registry(&mut |r| {
                    names_joined = r.names().iter().map(|s| s.to_string()).collect::<Vec<_>>().join(",");
                });
                Probe {
                    register_error: dup.err().map(|e| e.to_string()),
                    error: overridden.err().map(|e| e.to_string()),
                    match_names: vec![names_joined],
                    ..empty_probe()
                }
            },
            expected: ProbeExpect {
                register_error_contains: Some("path registry entry already exists".to_string()),
                match_names: Some(vec!["a".to_string()]),
                ..ProbeExpect::default()
            },
        },
    ];

    let mut report = TestReport::new(
        "composed_path_notebook_cases",
        "Adapter suite for src/adapters/composed.rs: ComposedPathContentsService end-to-end",
    );
    for case in &test_data {
        let title = new_test_title!(case.test_title.clone());
        report.begin_case(title);
        let probe = (case.run)();
        check(&mut report, &probe, &case.expected);
    }
    report.finish();
}
