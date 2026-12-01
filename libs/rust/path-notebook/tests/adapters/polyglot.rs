//! Adapter suite for `src/adapters/polyglot.rs` (ADR 0004/0009): the
//! polyglot routers — `PolyglotLocator` routes references by `locators`
//! hints, then scheme (`descriptor().schemes`), then default; the resolved
//! id is stamped at `metadata.dynrt.locator`. `PolyglotKernelDispatcher`
//! routes cells by `metadata.dynrt.kernels` hints, then the `kernel` hint
//! (unknown = explicit NotFound), then default; `prepare` delegates (the
//! sub-dispatcher stamps the resolved `metadata.dynrt.kernel`) and `execute`
//! reads that resolution.

use dyn_rt_jupyter_notebook_runtime::adapters::block_on::block_on;
use dyn_rt_jupyter_notebook_runtime::adapters::kernel::fn_locator::FnLocator;
use dyn_rt_jupyter_notebook_runtime::adapters::kernel::keys::{
    REF_KERNELS, REF_LOCATORS, REF_SCHEME,
};
use dyn_rt_jupyter_notebook_runtime::adapters::kernel::runtimes::{FnKernel, fn_ref, handler};
use dyn_rt_jupyter_notebook_runtime::domain::wire::{
    CELL_METADATA, CELL_SOURCE, DYNRT_CONTRACT, DYNRT_KERNEL, DYNRT_LOCATOR, DYNRT_METADATA,
};
use dyn_rt_jupyter_notebook_runtime::domain::{
    EntityMap, KernelDispatcher, Locator, LocatorError, box_reflect, kernel_id_of, set_dynrt,
};
use dyn_rt_jupyter_notebook_runtime::{async_trait, entity_map};
use dyn_rt_path_notebook::adapters::cell_ref::{CELL_REF_ID, CellRefLocator};
use dyn_rt_path_notebook::adapters::polyglot::{PolyglotKernelDispatcher, PolyglotLocator};
use dyn_rt_test_support::{TestReport, new_test_title};

/// A stub locator with a fixed id, for routing probes.
struct StubLocator {
    id: &'static str,
    marker: &'static str,
}

#[async_trait(?Send)]
impl Locator for StubLocator {
    fn id(&self) -> &str {
        self.id
    }

    async fn locate(&self, _reference: &EntityMap) -> Result<EntityMap, LocatorError> {
        Ok(entity_map! { CELL_SOURCE => self.marker.to_string() })
    }
}

fn add_kernel() -> FnKernel {
    FnKernel::new().register(
        "add",
        &["a", "b"],
        handler(|_ctx, args| {
            Ok(entity_map! { "value" => args.get_i64("a").unwrap_or(0) + args.get_i64("b").unwrap_or(0) })
        }),
    )
}

/// Read a string out of `cell.metadata.dynrt.<key>`.
fn dynrt_str(cell: &EntityMap, key: &str) -> Option<String> {
    cell.get(CELL_METADATA)
        .and_then(|m| m.reflect_as_any().downcast_ref::<EntityMap>())
        .and_then(|m| m.get(DYNRT_METADATA))
        .and_then(|d| d.reflect_as_any().downcast_ref::<EntityMap>())
        .and_then(|d| d.get_str(key))
        .map(|s| s.to_string())
}

/// What one case observes.
struct Probe {
    error: Option<String>,
    source: Option<String>,
    contract: Option<String>,
    locator_id: Option<String>,
    resolved_kernel: Option<String>,
    value: Option<i64>,
}

fn empty_probe() -> Probe {
    Probe {
        error: None,
        source: None,
        contract: None,
        locator_id: None,
        resolved_kernel: None,
        value: None,
    }
}

#[derive(Default)]
struct ProbeExpect {
    error_contains: Option<String>,
    source: Option<String>,
    contract: Option<String>,
    locator_id: Option<String>,
    resolved_kernel: Option<String>,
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
    if let Some(w) = &want.source {
        if probe.source.as_ref() != Some(w) {
            report.fail_case(format!("source: expected {w:?}, got {:?}", probe.source));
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
    if let Some(w) = &want.locator_id {
        if probe.locator_id.as_ref() != Some(w) {
            report.fail_case(format!(
                "locator id: expected {w:?}, got {:?}",
                probe.locator_id
            ));
        }
    }
    if let Some(w) = &want.resolved_kernel {
        if probe.resolved_kernel.as_ref() != Some(w) {
            report.fail_case(format!(
                "resolved kernel: expected {w:?}, got {:?}",
                probe.resolved_kernel
            ));
        }
    }
    if let Some(w) = want.value {
        if probe.value != Some(w) {
            report.fail_case(format!("value: expected {w}, got {:?}", probe.value));
        }
    }
}

struct PolyglotCase {
    test_title: Option<String>,
    run: fn() -> Probe,
    expected: ProbeExpect,
}

#[test]
fn polyglot_cases() {
    let test_data: Vec<PolyglotCase> = vec![
        PolyglotCase {
            test_title: Some(
                "PolyglotLocator: a locators hint naming a registered locator wins and is stamped at metadata.dynrt.locator"
                    .to_string(),
            ),
            run: || {
                let locator = PolyglotLocator::new()
                    .register(CellRefLocator::new())
                    .register(StubLocator { id: "other", marker: "from-other" })
                    .with_default(CELL_REF_ID);
                let reference = entity_map! {
                    REF_SCHEME => "cell".to_string(),
                    "cell" => entity_map! { CELL_SOURCE => "inline".to_string() },
                    REF_LOCATORS => vec!["other".to_string()],
                };
                let outcome = block_on(locator.locate(&reference));
                match outcome {
                    Ok(cell) => Probe {
                        source: cell.get_str(CELL_SOURCE).map(|s| s.to_string()),
                        locator_id: dynrt_str(&cell, DYNRT_LOCATOR),
                        ..empty_probe()
                    },
                    Err(err) => Probe {
                        error: Some(err.to_string()),
                        ..empty_probe()
                    },
                }
            },
            expected: ProbeExpect {
                source: Some("from-other".to_string()),
                locator_id: Some("other".to_string()),
                ..ProbeExpect::default()
            },
        },
        PolyglotCase {
            test_title: Some(
                "PolyglotLocator: absent hints fall back to scheme matching against the locator descriptors"
                    .to_string(),
            ),
            run: || {
                let locator = PolyglotLocator::new()
                    .register(StubLocator { id: "other", marker: "from-other" })
                    .register(CellRefLocator::new())
                    .with_default("other");
                // fn_ref carries scheme "fn"; only cell-ref declares it
                let reference = fn_ref("add", entity_map! { "a" => 1i64, "b" => 2i64 });
                let outcome = block_on(locator.locate(&reference));
                match outcome {
                    Ok(cell) => Probe {
                        contract: dynrt_str(&cell, DYNRT_CONTRACT),
                        locator_id: dynrt_str(&cell, DYNRT_LOCATOR),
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
                locator_id: Some(CELL_REF_ID.to_string()),
                ..ProbeExpect::default()
            },
        },
        PolyglotCase {
            test_title: Some(
                "PolyglotLocator: no hints and no scheme match falls back to the default locator"
                    .to_string(),
            ),
            run: || {
                let locator = PolyglotLocator::new()
                    .register(CellRefLocator::new())
                    .register(StubLocator { id: "other", marker: "from-default" })
                    .with_default("other");
                let reference = entity_map! { "anything" => true };
                let outcome = block_on(locator.locate(&reference));
                match outcome {
                    Ok(cell) => Probe {
                        source: cell.get_str(CELL_SOURCE).map(|s| s.to_string()),
                        locator_id: dynrt_str(&cell, DYNRT_LOCATOR),
                        ..empty_probe()
                    },
                    Err(err) => Probe {
                        error: Some(err.to_string()),
                        ..empty_probe()
                    },
                }
            },
            expected: ProbeExpect {
                source: Some("from-default".to_string()),
                locator_id: Some("other".to_string()),
                ..ProbeExpect::default()
            },
        },
        PolyglotCase {
            test_title: Some(
                "PolyglotLocator: no registered locator, no default is an explicit UnsupportedReference"
                    .to_string(),
            ),
            run: || {
                let locator = PolyglotLocator::new();
                let reference = entity_map! { REF_SCHEME => "fn".to_string() };
                let outcome = block_on(locator.locate(&reference));
                Probe {
                    error: outcome.err().map(|e| e.to_string()),
                    ..empty_probe()
                }
            },
            expected: ProbeExpect {
                error_contains: Some("unsupported reference: no locator for reference".to_string()),
                ..ProbeExpect::default()
            },
        },
        PolyglotCase {
            test_title: Some(
                "PolyglotKernelDispatcher: prepare routes on the cell's kernels hints and the resolved kernel id is stamped; execute then runs it"
                    .to_string(),
            ),
            run: || {
                let dispatcher = PolyglotKernelDispatcher::new()
                    .register(add_kernel())
                    .with_default("fn");
                // locate a callable cell that carries a kernels hint
                let mut reference = fn_ref("add", entity_map! { "a" => 1i64, "b" => 2i64 });
                reference.insert(REF_KERNELS, box_reflect(vec!["fn".to_string()]));
                let cell = block_on(FnLocator::new().locate(&reference)).expect("locate");
                let prepared = block_on(dispatcher.prepare(&cell));
                match prepared {
                    Ok(prepared) => {
                        let resolved = kernel_id_of(&prepared.cell).map(|s| s.to_string());
                        let outcome = block_on(dispatcher.execute(&prepared.cell, prepared.context.as_ref()));
                        match outcome {
                            Ok(result) => Probe {
                                resolved_kernel: resolved,
                                value: result.get_i64("value"),
                                ..empty_probe()
                            },
                            Err(err) => Probe {
                                resolved_kernel: resolved,
                                error: Some(err.to_string()),
                                ..empty_probe()
                            },
                        }
                    }
                    Err(err) => Probe {
                        error: Some(err.to_string()),
                        ..empty_probe()
                    },
                }
            },
            expected: ProbeExpect {
                resolved_kernel: Some("fn".to_string()),
                value: Some(3),
                ..ProbeExpect::default()
            },
        },
        PolyglotCase {
            test_title: Some(
                "PolyglotKernelDispatcher: an unknown kernels hint is skipped (hints are preferences) and the default serves"
                    .to_string(),
            ),
            run: || {
                let dispatcher = PolyglotKernelDispatcher::new()
                    .register(add_kernel())
                    .with_default("fn");
                let mut reference = fn_ref("add", entity_map! { "a" => 4i64, "b" => 5i64 });
                reference.insert(REF_KERNELS, box_reflect(vec!["python".to_string()]));
                let cell = block_on(FnLocator::new().locate(&reference)).expect("locate");
                let prepared = block_on(dispatcher.prepare(&cell));
                match prepared {
                    Ok(prepared) => Probe {
                        resolved_kernel: kernel_id_of(&prepared.cell).map(|s| s.to_string()),
                        ..empty_probe()
                    },
                    Err(err) => Probe {
                        error: Some(err.to_string()),
                        ..empty_probe()
                    },
                }
            },
            expected: ProbeExpect {
                resolved_kernel: Some("fn".to_string()),
                ..ProbeExpect::default()
            },
        },
        PolyglotCase {
            test_title: Some(
                "PolyglotKernelDispatcher: a metadata.dynrt.kernel hint naming an UNREGISTERED kernel is an explicit resolution failure"
                    .to_string(),
            ),
            run: || {
                let dispatcher = PolyglotKernelDispatcher::new()
                    .register(add_kernel())
                    .with_default("fn");
                let mut cell = block_on(FnLocator::new().locate(&fn_ref("add", entity_map! {}))).expect("locate");
                set_dynrt(&mut cell, DYNRT_KERNEL, box_reflect("python".to_string()));
                let outcome = block_on(dispatcher.prepare(&cell));
                Probe {
                    error: outcome.err().map(|e| e.to_string()),
                    ..empty_probe()
                }
            },
            expected: ProbeExpect {
                error_contains: Some("not found: cell requests kernel \"python\"".to_string()),
                ..ProbeExpect::default()
            },
        },
        PolyglotCase {
            test_title: Some(
                "PolyglotKernelDispatcher: execute without prepare (no resolved kernel on the cell) is an explicit error"
                    .to_string(),
            ),
            run: || {
                let dispatcher = PolyglotKernelDispatcher::new()
                    .register(add_kernel())
                    .with_default("fn");
                let cell = block_on(FnLocator::new().locate(&fn_ref("add", entity_map! {}))).expect("locate");
                let ctx = block_on(dispatcher.context()).expect("context");
                let outcome = block_on(dispatcher.execute(&cell, ctx.as_ref()));
                Probe {
                    error: outcome.err().map(|e| e.to_string()),
                    ..empty_probe()
                }
            },
            expected: ProbeExpect {
                error_contains: Some("no resolved metadata.dynrt.kernel; prepare first".to_string()),
                ..ProbeExpect::default()
            },
        },
    ];

    let mut report = TestReport::new(
        "polyglot_cases",
        "Adapter suite for src/adapters/polyglot.rs: PolyglotLocator + PolyglotKernelDispatcher",
    );
    for case in &test_data {
        let title = new_test_title!(case.test_title.clone());
        report.begin_case(title);
        let probe = (case.run)();
        check(&mut report, &probe, &case.expected);
    }
    report.finish();
}
