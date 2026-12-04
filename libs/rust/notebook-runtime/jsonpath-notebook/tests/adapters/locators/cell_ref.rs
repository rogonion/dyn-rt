//! Adapter suite for `src/adapters/cell_ref.rs` (ADR 0004/0009): the
//! `CellRefLocator` — `cell`-scheme inline cells and `fn`-scheme delegation
//! to the notebook-runtime `FnLocator` (slug or inline handler), with the
//! routing hints stamped into the resolved cell.

use dyn_rt_jsonpath_notebook::adapters::cell_ref::{CELL_REF_ID, CellRefLocator, REF_CELL_INLINE};
use dyn_rt_notebook_runtime::adapters::block_on::block_on;
use dyn_rt_notebook_runtime::adapters::keys::{REF_KERNELS, REF_LOCATORS, REF_SCHEME, SCHEME_CELL};
use dyn_rt_notebook_runtime::adapters::runtimes::{fn_inline, fn_ref, handler};
use dyn_rt_notebook_runtime::domain::nbformat::{
    CELL_ID, CELL_METADATA, CELL_SOURCE, CELL_TYPE, DYNRT_ARGS, DYNRT_CONTRACT, DYNRT_FN,
    DYNRT_HANDLER, DYNRT_KERNELS, DYNRT_METADATA,
};
use dyn_rt_notebook_runtime::domain::{EntityMap, Locator};
use dyn_rt_notebook_runtime::entity_map;
use dyn_rt_rust_fn::FnLocator;
use dyn_rt_test_support::{TestReport, new_test_title};

/// Read a string out of `cell.metadata.dynrt.<key>`.
fn dynrt_str(cell: &EntityMap, key: &str) -> Option<String> {
    cell.get(CELL_METADATA)
        .and_then(|m| m.reflect_as_any().downcast_ref::<EntityMap>())
        .and_then(|m| m.get(DYNRT_METADATA))
        .and_then(|d| d.reflect_as_any().downcast_ref::<EntityMap>())
        .and_then(|d| d.get_str(key))
        .map(|s| s.to_string())
}

fn dynrt_has_handler(cell: &EntityMap) -> bool {
    cell.get(CELL_METADATA)
        .and_then(|m| m.reflect_as_any().downcast_ref::<EntityMap>())
        .and_then(|m| m.get(DYNRT_METADATA))
        .and_then(|d| d.reflect_as_any().downcast_ref::<EntityMap>())
        .is_some_and(|d| d.get(DYNRT_HANDLER).is_some())
}

fn inline_cell() -> EntityMap {
    entity_map! {
        CELL_TYPE => "code".to_string(),
        CELL_ID => "inline-1".to_string(),
        CELL_SOURCE => "x".to_string(),
    }
}

/// What one case observes.
struct Probe {
    error: Option<String>,
    cell_source: Option<String>,
    contract: Option<String>,
    fn_slug: Option<String>,
    has_handler: bool,
    args_a: Option<i64>,
    kernels_hint: Vec<String>,
    locator_hint: Vec<String>,
    descriptor_id: Option<String>,
    descriptor_schemes: Vec<String>,
}

fn empty_probe() -> Probe {
    Probe {
        error: None,
        cell_source: None,
        contract: None,
        fn_slug: None,
        has_handler: false,
        args_a: None,
        kernels_hint: Vec::new(),
        locator_hint: Vec::new(),
        descriptor_id: None,
        descriptor_schemes: Vec::new(),
    }
}

#[derive(Default)]
struct ProbeExpect {
    error_contains: Option<String>,
    source: Option<String>,
    contract: Option<String>,
    fn_slug: Option<String>,
    has_handler: Option<bool>,
    args_a: Option<i64>,
    kernels_hint: Option<Vec<String>>,
    locator_hint: Option<Vec<String>>,
    descriptor_id: Option<String>,
    descriptor_schemes: Option<Vec<String>>,
}

fn str_vec_of(cell: &EntityMap, dynrt_key: &str) -> Vec<String> {
    cell.get(CELL_METADATA)
        .and_then(|m| m.reflect_as_any().downcast_ref::<EntityMap>())
        .and_then(|m| m.get(DYNRT_METADATA))
        .and_then(|d| d.reflect_as_any().downcast_ref::<EntityMap>())
        .and_then(|d| d.get(dynrt_key))
        .and_then(|v| v.reflect_as_any().downcast_ref::<Vec<String>>())
        .cloned()
        .unwrap_or_default()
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
    if let Some(w) = &want.source {
        if probe.cell_source.as_ref() != Some(w) {
            report.fail_case(format!(
                "source: expected {w:?}, got {:?}",
                probe.cell_source
            ));
        }
    }
    if let Some(w) = &want.contract {
        if probe.contract.as_ref() != Some(w) {
            report.fail_case(format!(
                "contract: expected {w:?}, got {:?}",
                probe.contract
            ));
        }
    }
    if let Some(w) = &want.fn_slug {
        if probe.fn_slug.as_ref() != Some(w) {
            report.fail_case(format!("fn slug: expected {w:?}, got {:?}", probe.fn_slug));
        }
    }
    if let Some(w) = want.has_handler {
        if probe.has_handler != w {
            report.fail_case(format!(
                "has_handler: expected {w}, got {}",
                probe.has_handler
            ));
        }
    }
    if let Some(w) = want.args_a {
        if probe.args_a != Some(w) {
            report.fail_case(format!("args.a: expected {w}, got {:?}", probe.args_a));
        }
    }
    if let Some(w) = &want.kernels_hint {
        if &probe.kernels_hint != w {
            report.fail_case(format!(
                "kernels hint: expected {w:?}, got {:?}",
                probe.kernels_hint
            ));
        }
    }
    if let Some(w) = &want.locator_hint {
        if &probe.locator_hint != w {
            report.fail_case(format!(
                "locators hint: expected {w:?}, got {:?}",
                probe.locator_hint
            ));
        }
    }
    if let Some(w) = &want.descriptor_id {
        if probe.descriptor_id.as_ref() != Some(w) {
            report.fail_case(format!(
                "descriptor id: expected {w:?}, got {:?}",
                probe.descriptor_id
            ));
        }
    }
    if let Some(w) = &want.descriptor_schemes {
        if &probe.descriptor_schemes != w {
            report.fail_case(format!(
                "descriptor schemes: expected {w:?}, got {:?}",
                probe.descriptor_schemes
            ));
        }
    }
}

struct CellRefCase {
    test_title: Option<String>,
    run: fn() -> Probe,
    expected: ProbeExpect,
}

#[test]
fn cell_ref_locator_cases() {
    let test_data: Vec<CellRefCase> = vec![
        CellRefCase {
            test_title: Some(
                "scheme \"cell\" resolves the inline cell and stamps the routing hints into metadata.dynrt"
                    .to_string(),
            ),
            run: || {
                let locator = CellRefLocator::new();
                let reference = entity_map! {
                    REF_SCHEME => SCHEME_CELL.to_string(),
                    REF_CELL_INLINE => inline_cell(),
                    REF_LOCATORS => vec!["cell-ref".to_string()],
                    REF_KERNELS => vec!["fn".to_string()],
                };
                let outcome = block_on(locator.locate(&reference));
                match outcome {
                    Ok(cell) => Probe {
                        cell_source: cell.get_str(CELL_SOURCE).map(|s| s.to_string()),
                        kernels_hint: str_vec_of(&cell, DYNRT_KERNELS),
                        locator_hint: str_vec_of(&cell, "locators"),
                        ..empty_probe()
                    },
                    Err(err) => Probe {
                        error: Some(err.to_string()),
                        ..empty_probe()
                    },
                }
            },
            expected: ProbeExpect {
                source: Some("x".to_string()),
                kernels_hint: Some(vec!["fn".to_string()]),
                locator_hint: Some(vec!["cell-ref".to_string()]),
                ..ProbeExpect::default()
            },
        },
        CellRefCase {
            test_title: Some(
                "scheme \"fn\" delegates to the FnLocator: slug reference resolves to a callable cell"
                    .to_string(),
            ),
            run: || {
                // the locator OWNS the registry: a registered slug resolves to a
                // cell carrying the function pointer (metadata.dynrt.handler)
                let locator = CellRefLocator::with_fn_locator(
                    FnLocator::new().register(
                        "add",
                        &["a"],
                        handler(|_ctx, _args| Ok(entity_map! { "value" => 0i64 })),
                    ),
                );
                let reference = fn_ref("add", entity_map! { "a" => 1i64 });
                let outcome = block_on(locator.locate(&reference));
                match outcome {
                    Ok(cell) => {
                        let args = cell
                            .get(CELL_METADATA)
                            .and_then(|m| m.reflect_as_any().downcast_ref::<EntityMap>())
                            .and_then(|m| m.get(DYNRT_METADATA))
                            .and_then(|d| d.reflect_as_any().downcast_ref::<EntityMap>())
                            .and_then(|d| d.get(DYNRT_ARGS))
                            .and_then(|a| a.reflect_as_any().downcast_ref::<EntityMap>())
                            .cloned()
                            .unwrap_or_default();
                        Probe {
                            contract: dynrt_str(&cell, DYNRT_CONTRACT),
                            fn_slug: dynrt_str(&cell, DYNRT_FN),
                            has_handler: dynrt_has_handler(&cell),
                            args_a: args.get_i64("a"),
                            ..empty_probe()
                        }
                    }
                    Err(err) => Probe {
                        error: Some(err.to_string()),
                        ..empty_probe()
                    },
                }
            },
            expected: ProbeExpect {
                contract: Some("fn".to_string()),
                fn_slug: Some("add".to_string()),
                has_handler: Some(true),
                args_a: Some(1),
                ..ProbeExpect::default()
            },
        },
        CellRefCase {
            test_title: Some(
                "an UNREGISTERED slug is an explicit NotFound at locate (the kernel never sees the registry)"
                    .to_string(),
            ),
            run: || {
                let locator = CellRefLocator::new();
                let reference = fn_ref("nope", entity_map! {});
                let outcome = block_on(locator.locate(&reference));
                Probe {
                    error: outcome.err().map(|e| e.to_string()),
                    ..empty_probe()
                }
            },
            expected: ProbeExpect {
                error_contains: Some("no fn registered for slug \"nope\"".to_string()),
                ..ProbeExpect::default()
            },
        },
        CellRefCase {
            test_title: Some(
                "an inline handler rides in the fn prop and lands at metadata.dynrt.handler".to_string(),
            ),
            run: || {
                let locator = CellRefLocator::new();
                let reference = fn_inline(
                    handler(|_ctx, _args| Ok(entity_map! { "value" => 1i64 })),
                    entity_map! {},
                );
                let outcome = block_on(locator.locate(&reference));
                match outcome {
                    Ok(cell) => Probe {
                        contract: dynrt_str(&cell, DYNRT_CONTRACT),
                        has_handler: dynrt_has_handler(&cell),
                        ..empty_probe()
                    },
                    Err(err) => Probe {
                        error: Some(err.to_string()),
                        ..empty_probe()
                    },
                }
            },
            expected: ProbeExpect {
                contract: Some("fn".to_string()),
                has_handler: Some(true),
                ..ProbeExpect::default()
            },
        },
        CellRefCase {
            test_title: Some(
                "a cell-scheme reference missing the 'cell' prop is an explicit UnsupportedReference"
                    .to_string(),
            ),
            run: || {
                let locator = CellRefLocator::new();
                let reference = entity_map! { REF_SCHEME => SCHEME_CELL.to_string() };
                let outcome = block_on(locator.locate(&reference));
                Probe {
                    error: outcome.err().map(|e| e.to_string()),
                    ..empty_probe()
                }
            },
            expected: ProbeExpect {
                error_contains: Some("unsupported reference: cell reference missing 'cell' entity".to_string()),
                ..ProbeExpect::default()
            },
        },
        CellRefCase {
            test_title: Some("an unknown scheme is an explicit error, never a fallback".to_string()),
            run: || {
                let locator = CellRefLocator::new();
                let reference = entity_map! { REF_SCHEME => "remote".to_string() };
                let outcome = block_on(locator.locate(&reference));
                Probe {
                    error: outcome.err().map(|e| e.to_string()),
                    ..empty_probe()
                }
            },
            expected: ProbeExpect {
                error_contains: Some("does not serve scheme \"remote\"".to_string()),
                ..ProbeExpect::default()
            },
        },
        CellRefCase {
            test_title: Some(
                "the locator id is \"cell-ref\" and its descriptor declares the cell/fn schemes".to_string(),
            ),
            run: || {
                let locator = CellRefLocator::new();
                let descriptor = locator.descriptor();
                let schemes = descriptor
                    .get("schemes")
                    .and_then(|v| v.reflect_as_any().downcast_ref::<Vec<String>>())
                    .cloned()
                    .unwrap_or_default();
                Probe {
                    descriptor_id: descriptor.get_str("id").map(|s| s.to_string()),
                    descriptor_schemes: schemes,
                    ..empty_probe()
                }
            },
            expected: ProbeExpect {
                descriptor_id: Some(CELL_REF_ID.to_string()),
                descriptor_schemes: Some(vec!["cell".to_string(), "fn".to_string()]),
                ..ProbeExpect::default()
            },
        },
    ];

    let mut report = TestReport::new(
        "cell_ref_locator_cases",
        "Adapter suite for src/adapters/cell_ref.rs: the CellRefLocator",
    );
    for case in &test_data {
        let title = new_test_title!(case.test_title.clone());
        report.begin_case(title);
        let probe = (case.run)();
        check(&mut report, &probe, &case.expected);
    }
    report.finish();
}
