//! Adapter suite for `src/adapters/runtimes/fn_backend.rs` (ADR 0004/0009):
//! the in-program fn runtime — `FnSource` + `FnKernel` (also bundled as
//! `FnBackend`), driving hooks itself, with the id/descriptor system.

use std::cell::RefCell;
use std::rc::Rc;

use dyn_rt_notebook_runtime::adapters::block_on::block_on;
use dyn_rt_notebook_runtime::adapters::hooks::hooks_entity;
use dyn_rt_notebook_runtime::adapters::keys::{
    CTX_DISPATCHER_DESCRIPTOR, DESC_CONTRACTS, DESC_ID, DESC_KIND, DESC_LANGUAGES,
};
use dyn_rt_notebook_runtime::adapters::keys::{REF_ARGS, REF_FN};
use dyn_rt_notebook_runtime::adapters::runtimes::DynRtNotebookRuntime;
use dyn_rt_notebook_runtime::adapters::runtimes::testkit::{MockSource, recording_handler};
use dyn_rt_notebook_runtime::adapters::runtimes::{Handler, handler};
use dyn_rt_notebook_runtime::domain::nbformat::{
    CELL_ID, CELL_METADATA, DYNRT_ARGS, DYNRT_CONTRACT, DYNRT_FN, DYNRT_HANDLER, DYNRT_KERNEL,
    DYNRT_METADATA,
};
use dyn_rt_notebook_runtime::domain::{
    Context, EntityMap, Kernel, KernelError, SourceService, box_reflect,
};
use dyn_rt_notebook_runtime::{NotebookRuntime, async_trait, entity_map, kernel_id_of, set_dynrt};
use dyn_rt_reflect::Reflect;
use dyn_rt_rust_fn::FN_ID;
use dyn_rt_rust_fn::{FnBackend, FnSource};
use dyn_rt_test_support::{TestReport, new_test_title};

fn reference_fn(slug: &str, args: EntityMap) -> EntityMap {
    entity_map! {
        REF_FN => slug.to_string(),
        REF_ARGS => args,
    }
}

/// A script-kind cell (to prove the fn runtime refuses it explicitly).
fn script_cell(id: &str) -> EntityMap {
    let mut dynrt = EntityMap::new();
    dynrt.insert(DYNRT_CONTRACT, box_reflect("script".to_string()));
    let mut metadata = EntityMap::new();
    metadata.insert(DYNRT_METADATA, box_reflect(dynrt));
    entity_map! {
        "cell_type" => "code".to_string(),
        CELL_ID => id.to_string(),
        "source" => "print(1)".to_string(),
        CELL_METADATA => metadata,
    }
}

fn callable_cell(slug: &str) -> EntityMap {
    let mut dynrt = EntityMap::new();
    dynrt.insert(DYNRT_CONTRACT, box_reflect("fn".to_string()));
    dynrt.insert(DYNRT_FN, box_reflect(slug.to_string()));
    dynrt.insert(DYNRT_ARGS, box_reflect(entity_map! {}));
    let mut metadata = EntityMap::new();
    metadata.insert(DYNRT_METADATA, box_reflect(dynrt));
    entity_map! {
        "cell_type" => "code".to_string(),
        CELL_ID => slug.to_string(),
        "source" => "".to_string(),
        CELL_METADATA => metadata,
    }
}

/// A handler that echoes the host capability `app.name` from the ctx.
struct AppName;

#[async_trait(?Send)]
impl Handler for AppName {
    async fn call(&self, ctx: &dyn Context, _args: &EntityMap) -> Result<EntityMap, KernelError> {
        let name = ctx
            .get("app.name", None)
            .await
            .ok()
            .and_then(|v| v.reflect_as_any().downcast_ref::<String>().cloned())
            .unwrap_or_default();
        Ok(entity_map! { "app" => name })
    }
}

/// What one case observes.
struct Probe {
    error: Option<String>,
    value: Option<i64>,
    app: Option<String>,
    hook_log: Vec<String>,
    cell_contract: Option<String>,
    cell_fn: Option<String>,
    cell_has_handler: Option<bool>,
    cell_args_a: Option<i64>,
    kernel_id: Option<String>,
    source_id: Option<String>,
    descriptor_id: Option<String>,
    descriptor_kind: Option<String>,
    descriptor_contracts: Vec<String>,
    descriptor_languages: Vec<String>,
    prepared_kernel: Option<String>,
}

struct FnCase {
    test_title: Option<String>,
    run: fn() -> Probe,
    expected: ProbeExpect,
}

#[derive(Default)]
struct ProbeExpect {
    error_contains: Option<String>,
    value: Option<i64>,
    app: Option<String>,
    hook_log: Option<Vec<String>>,
    cell_contract: Option<String>,
    cell_fn: Option<String>,
    cell_has_handler: Option<bool>,
    cell_args_a: Option<i64>,
    kernel_id: Option<String>,
    source_id: Option<String>,
    descriptor_id: Option<String>,
    descriptor_kind: Option<String>,
    descriptor_contracts: Option<Vec<String>>,
    descriptor_languages: Option<Vec<String>>,
    prepared_kernel: Option<String>,
}

fn check(report: &mut TestReport, probe: &Probe, want: &ProbeExpect) {
    match (&probe.error, &want.error_contains) {
        (Some(err), Some(w)) => {
            if !err.to_string().contains(w.as_str()) {
                report.fail_case(format!("error: expected to contain {w:?}, got {err}"));
            }
        }
        (Some(err), None) => report.fail_case(format!("unexpected error: {err}")),
        (None, Some(w)) => report.fail_case(format!("expected error containing {w:?}, got Ok")),
        (None, None) => {}
    }
    if let Some(w) = want.value {
        if probe.value != Some(w) {
            report.fail_case(format!("value: expected {w}, got {:?}", probe.value));
        }
    }
    if let Some(w) = &want.app {
        if probe.app.as_ref() != Some(w) {
            report.fail_case(format!("app: expected {w:?}, got {:?}", probe.app));
        }
    }
    if let Some(w) = &want.hook_log {
        if &probe.hook_log != w {
            report.fail_case(format!(
                "hook_log: expected {w:?}, got {:?}",
                probe.hook_log
            ));
        }
    }
    if let Some(w) = &want.cell_contract {
        if probe.cell_contract.as_ref() != Some(w) {
            report.fail_case(format!(
                "cell contract: expected {w:?}, got {:?}",
                probe.cell_contract
            ));
        }
    }
    if let Some(w) = &want.cell_fn {
        if probe.cell_fn.as_ref() != Some(w) {
            report.fail_case(format!("cell fn: expected {w:?}, got {:?}", probe.cell_fn));
        }
    }
    if let Some(w) = want.cell_args_a {
        if probe.cell_args_a != Some(w) {
            report.fail_case(format!(
                "cell args.a: expected {w}, got {:?}",
                probe.cell_args_a
            ));
        }
    }
    if let Some(w) = want.cell_has_handler {
        if probe.cell_has_handler != Some(w) {
            report.fail_case(format!(
                "cell handler pointer: expected {w}, got {:?}",
                probe.cell_has_handler
            ));
        }
    }
    if let Some(w) = &want.kernel_id {
        if probe.kernel_id.as_ref() != Some(w) {
            report.fail_case(format!(
                "kernel id: expected {w:?}, got {:?}",
                probe.kernel_id
            ));
        }
    }
    if let Some(w) = &want.source_id {
        if probe.source_id.as_ref() != Some(w) {
            report.fail_case(format!(
                "source id: expected {w:?}, got {:?}",
                probe.source_id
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
    if let Some(w) = &want.descriptor_kind {
        if probe.descriptor_kind.as_ref() != Some(w) {
            report.fail_case(format!(
                "descriptor kind: expected {w:?}, got {:?}",
                probe.descriptor_kind
            ));
        }
    }
    if let Some(w) = &want.descriptor_contracts {
        if &probe.descriptor_contracts != w {
            report.fail_case(format!(
                "descriptor contracts: expected {w:?}, got {:?}",
                probe.descriptor_contracts
            ));
        }
    }
    if let Some(w) = &want.descriptor_languages {
        if &probe.descriptor_languages != w {
            report.fail_case(format!(
                "descriptor languages: expected {w:?}, got {:?}",
                probe.descriptor_languages
            ));
        }
    }
    if let Some(w) = &want.prepared_kernel {
        if probe.prepared_kernel.as_ref() != Some(w) {
            report.fail_case(format!(
                "prepared kernel: expected {w:?}, got {:?}",
                probe.prepared_kernel
            ));
        }
    }
}

#[test]
fn fn_runtime_cases() {
    let test_data: Vec<FnCase> = vec![
        FnCase {
            test_title: Some(
                "a registered fn runs end-to-end through NotebookRuntime (reference {fn, args})"
                    .to_string(),
            ),
            run: || {
                let runtime = FnBackend::new()
                    .register(
                        "add",
                        &["a", "b"],
                        handler(|_ctx, args| Ok(entity_map! { "value" => args.get_i64("a").unwrap_or(0) + args.get_i64("b").unwrap_or(0) })),
                    )
                    .into_runtime();
                let reference = reference_fn("add", entity_map! { "a" => 1i64, "b" => 2i64 });
                let outcome = block_on(runtime.run(&reference));
                Probe {
                    error: outcome.as_ref().err().map(|e| e.to_string()),
                    value: outcome.as_ref().ok().and_then(|r| r.get_i64("value")),
                    ..empty_probe()
                }
            },
            expected: ProbeExpect {
                value: Some(3),
                ..ProbeExpect::default()
            },
        },
        FnCase {
            test_title: Some(
                "a missing required arg is the adapter-owned FnError::MissingArg".to_string(),
            ),
            run: || {
                let runtime = FnBackend::new()
                    .register(
                        "add",
                        &["a", "b"],
                        handler(|_ctx, _args| Ok(entity_map! {})),
                    )
                    .into_runtime();
                let reference = reference_fn("add", entity_map! { "a" => 1i64 });
                let outcome = block_on(runtime.run(&reference));
                Probe {
                    error: outcome.as_ref().err().map(|e| e.to_string()),
                    ..empty_probe()
                }
            },
            expected: ProbeExpect {
                error_contains: Some(
                    "cell executor: dispatcher: adapter error: missing required arg \"b\" for fn \"add\"".to_string(),
                ),
                ..ProbeExpect::default()
            },
        },
        FnCase {
            test_title: Some(
                "an unknown fn slug is a SourceError::NotFound at LOCATE (the source owns the registry; the kernel never sees it)"
                    .to_string(),
            ),
            run: || {
                let runtime = FnBackend::new().into_runtime();
                let reference = reference_fn("nope", entity_map! {});
                let outcome = block_on(runtime.run(&reference));
                Probe {
                    error: outcome.as_ref().err().map(|e| e.to_string()),
                    ..empty_probe()
                }
            },
            expected: ProbeExpect {
                error_contains: Some(
                    "source: reference not found: no fn registered for slug \"nope\"".to_string(),
                ),
                ..ProbeExpect::default()
            },
        },
        FnCase {
            test_title: Some(
                "a script-kind cell is an explicit unsupported_signature, never a fallback"
                    .to_string(),
            ),
            run: || {
                // drive the FnKernel directly with a script cell via a mock source
                let mut source = MockSource::new();
                source.add("nb", "c1", script_cell("c1"));
                let kernel = FnBackend::new().kernel;
                let runtime = DynRtNotebookRuntime::with(source, kernel);
                let reference =
                    entity_map! { "notebook" => "nb".to_string(), "cell" => "c1".to_string() };
                let outcome = block_on(runtime.run(&reference));
                Probe {
                    error: outcome.as_ref().err().map(|e| e.to_string()),
                    ..empty_probe()
                }
            },
            expected: ProbeExpect {
                error_contains: Some(
                    "cell executor: dispatcher: adapter error: unsupported signature: script".to_string(),
                ),
                ..ProbeExpect::default()
            },
        },
        FnCase {
            test_title: Some(
                "the source turns a {fn, args} reference into a callable cell".to_string(),
            ),
            run: || {
                // the source resolves the slug through its registry and embeds
                // the function POINTER (metadata.dynrt.handler) into the cell
                let source = FnBackend::new()
                    .register(
                        "charts.draw",
                        &["a"],
                        handler(|_ctx, _args| Ok(entity_map! { "value" => 0i64 })),
                    )
                    .source;
                let reference = reference_fn("charts.draw", entity_map! { "a" => 7i64 });
                let cell = block_on(source.retrieve(&reference)).expect("locate");
                let dynrt = cell
                    .get(CELL_METADATA)
                    .and_then(|m| m.reflect_as_any().downcast_ref::<EntityMap>())
                    .and_then(|m| m.get(DYNRT_METADATA))
                    .and_then(|d| d.reflect_as_any().downcast_ref::<EntityMap>())
                    .cloned()
                    .unwrap_or_default();
                Probe {
                    cell_contract: dynrt.get_str(DYNRT_CONTRACT).map(|s| s.to_string()),
                    cell_fn: dynrt.get_str(DYNRT_FN).map(|s| s.to_string()),
                    cell_has_handler: Some(dynrt.get(DYNRT_HANDLER).is_some()),
                    cell_args_a: dynrt
                        .get(DYNRT_ARGS)
                        .and_then(|a| a.reflect_as_any().downcast_ref::<EntityMap>())
                        .and_then(|a| a.get_i64("a")),
                    ..empty_probe()
                }
            },
            expected: ProbeExpect {
                cell_contract: Some("fn".to_string()),
                cell_fn: Some("charts.draw".to_string()),
                cell_has_handler: Some(true),
                cell_args_a: Some(7),
                ..ProbeExpect::default()
            },
        },
        FnCase {
            test_title: Some("handlers reach host capabilities through the context".to_string()),
            run: || {
                let runtime = FnBackend::new()
                    .with_capability("app.name", "dyn-rt".to_string())
                    .register("whoami", &[], Box::new(AppName))
                    .into_runtime();
                let reference = reference_fn("whoami", entity_map! {});
                let outcome = block_on(runtime.run(&reference));
                Probe {
                    error: outcome.as_ref().err().map(|e| e.to_string()),
                    app: outcome
                        .as_ref()
                        .ok()
                        .and_then(|r| r.get_str("app").map(|s| s.to_string())),
                    ..empty_probe()
                }
            },
            expected: ProbeExpect {
                app: Some("dyn-rt".to_string()),
                ..ProbeExpect::default()
            },
        },
        FnCase {
            test_title: Some(
                "the fn kernel drives dynrt:hooks itself around the handler call".to_string(),
            ),
            run: || {
                let hook_log = Rc::new(RefCell::new(Vec::new()));
                let fnrt = FnBackend::new()
                    .register(
                        "hook.begin",
                        &[],
                        recording_handler(hook_log.clone(), "begin", None),
                    )
                    .register(
                        "hook.output",
                        &[],
                        recording_handler(
                            hook_log.clone(),
                            "output",
                            Some(entity_map! { "wrapped" => true }),
                        ),
                    )
                    .register(
                        "hook.end",
                        &[],
                        recording_handler(hook_log.clone(), "end", None),
                    )
                    .register(
                        "work",
                        &[],
                        handler(|_ctx, _args| Ok(entity_map! { "value" => 5i64 })),
                    );
                // hook cells are LOCATED through the fn source, so they carry
                // the function pointer (metadata.dynrt.handler)
                let begin_cell = block_on(fnrt.source.retrieve(&reference_fn("hook.begin", entity_map! {}))).expect("locate begin");
                let output_cell = block_on(fnrt.source.retrieve(&reference_fn("hook.output", entity_map! {}))).expect("locate output");
                let end_cell = block_on(fnrt.source.retrieve(&reference_fn("hook.end", entity_map! {}))).expect("locate end");
                let runtime = fnrt
                    .with_capability(
                        "dynrt:hooks",
                        hooks_entity(Some(begin_cell), Some(output_cell), Some(end_cell)),
                    )
                    .into_runtime();
                let reference = reference_fn("work", entity_map! {});
                let outcome = block_on(runtime.run(&reference));
                Probe {
                    error: outcome.as_ref().err().map(|e| e.to_string()),
                    value: outcome
                        .as_ref()
                        .ok()
                        .and_then(|r| r.get_i64("value"))
                        .or(Some(-1))
                        .filter(|_| outcome.is_ok()),
                    hook_log: hook_log.borrow().clone(),
                    ..empty_probe()
                }
            },
            expected: ProbeExpect {
                hook_log: Some(vec![
                    "begin".to_string(),
                    "output(input)".to_string(),
                    "end".to_string(),
                ]),
                ..ProbeExpect::default()
            },
        },
        FnCase {
            test_title: Some(
                "port ids + descriptor keys identify the fn runtime (routing)".to_string(),
            ),
            run: || {
                let runtime =
                    FnBackend::new().register("x", &[], handler(|_ctx, _args| Ok(entity_map! {})));
                let kernel_id = runtime.kernel.id().to_string();
                let source_id = runtime.source.id().to_string();
                let ctx = block_on(runtime.kernel.context()).expect("context");
                let descriptor =
                    block_on(ctx.get(CTX_DISPATCHER_DESCRIPTOR, None)).expect("descriptor");
                let descriptor = descriptor
                    .reflect_as_any()
                    .downcast_ref::<EntityMap>()
                    .cloned()
                    .unwrap_or_default();
                Probe {
                    kernel_id: Some(kernel_id),
                    source_id: Some(source_id),
                    descriptor_id: descriptor.get_str(DESC_ID).map(|s| s.to_string()),
                    descriptor_kind: descriptor.get_str(DESC_KIND).map(|s| s.to_string()),
                    descriptor_contracts: descriptor
                        .get(DESC_CONTRACTS)
                        .and_then(|v| dyn_rt_reflect::as_sequence(v))
                        .map(|s| {
                            s.reflect_iter()
                                .filter_map(|i| {
                                    i.reflect_as_any().downcast_ref::<String>().cloned()
                                })
                                .collect()
                        })
                        .unwrap_or_default(),
                    descriptor_languages: descriptor
                        .get(DESC_LANGUAGES)
                        .and_then(|v| dyn_rt_reflect::as_sequence(v))
                        .map(|s| {
                            s.reflect_iter()
                                .filter_map(|i| {
                                    i.reflect_as_any().downcast_ref::<String>().cloned()
                                })
                                .collect()
                        })
                        .unwrap_or_default(),
                    ..empty_probe()
                }
            },
            expected: ProbeExpect {
                kernel_id: Some(FN_ID.to_string()),
                source_id: Some(FN_ID.to_string()),
                descriptor_id: Some(FN_ID.to_string()),
                descriptor_kind: Some("kernel".to_string()),
                descriptor_contracts: Some(vec!["callable".to_string()]),
                descriptor_languages: Some(vec!["rust".to_string()]),
                ..ProbeExpect::default()
            },
        },
        FnCase {
            test_title: Some(
                "prepare alone records the resolved kernel id at metadata.dynrt.kernel (no execution)"
                    .to_string(),
            ),
            run: || {
                let fnrt = FnBackend::new().register(
                    "add",
                    &["a", "b"],
                    handler(|_ctx, _args| Ok(entity_map! {})),
                );
                let prepared = block_on(fnrt.kernel.prepare(&callable_cell("add"))).expect("prepare");
                Probe {
                    prepared_kernel: kernel_id_of(&prepared.cell).map(|s| s.to_string()),
                    ..empty_probe()
                }
            },
            expected: ProbeExpect {
                prepared_kernel: Some(FN_ID.to_string()),
                ..ProbeExpect::default()
            },
        },
        FnCase {
            test_title: Some(
                "a cell hinting at another kernel id fails resolution with NotFound (not executable here)"
                    .to_string(),
            ),
            run: || {
                let mut cell = callable_cell("add");
                set_dynrt(&mut cell, DYNRT_KERNEL, box_reflect("python".to_string()));
                let mut source = MockSource::new();
                source.add("nb", "c1", cell);
                let kernel = FnBackend::new()
                    .register("add", &[], handler(|_ctx, _args| Ok(entity_map! {})))
                    .kernel;
                let runtime = DynRtNotebookRuntime::with(source, kernel);
                let reference =
                    entity_map! { "notebook" => "nb".to_string(), "cell" => "c1".to_string() };
                let outcome = block_on(runtime.run(&reference));
                Probe {
                    error: outcome.as_ref().err().map(|e| e.to_string()),
                    ..empty_probe()
                }
            },
            expected: ProbeExpect {
                error_contains: Some(
                    "cell executor: dispatcher: no kernel found: cell requests kernel \"python\"".to_string(),
                ),
                ..ProbeExpect::default()
            },
        },
        FnCase {
            test_title: Some(
                "an inline handler in the fn prop runs end-to-end without any registry entry".to_string(),
            ),
            run: || {
                let runtime = FnBackend::new().into_runtime();
                let reference = dyn_rt_notebook_runtime::adapters::runtimes::fn_inline(
                    handler(|_ctx, args| Ok(entity_map! { "value" => args.get_i64("n").unwrap_or(0) + 1 })),
                    entity_map! { "n" => 41i64 },
                );
                let outcome = block_on(runtime.run(&reference));
                Probe {
                    error: outcome.as_ref().err().map(|e| e.to_string()),
                    value: outcome.as_ref().ok().and_then(|r| r.get_i64("value")),
                    ..empty_probe()
                }
            },
            expected: ProbeExpect {
                value: Some(42),
                ..ProbeExpect::default()
            },
        },
        FnCase {
            test_title: Some(
                "an inline handler takes precedence over a registered slug in the same cell".to_string(),
            ),
            run: || {
                let fnrt = FnBackend::new().register(
                    "add",
                    &[],
                    handler(|_ctx, _args| Ok(entity_map! { "value" => 999i64 })),
                );
                // locate a slug reference, then graft the inline handler onto the cell
                let mut reference = reference_fn("add", entity_map! {});
                reference.insert(
                    "fn",
                    box_reflect(dyn_rt_notebook_runtime::adapters::runtimes::InlineHandler(
                        std::rc::Rc::from(handler(|_ctx, _args| {
                            Ok(entity_map! { "value" => 1i64 })
                        })),
                    )),
                );
                let outcome = block_on(fnrt.source.retrieve(&reference));
                let cell = outcome.expect("locate");
                let prepared = block_on(fnrt.kernel.prepare(&cell)).expect("prepare");
                let result = block_on(fnrt.kernel.execute(&prepared.cell, prepared.context.as_ref()));
                Probe {
                    error: result.as_ref().err().map(|e| e.to_string()),
                    value: result.as_ref().ok().and_then(|r| r.get_i64("value")),
                    ..empty_probe()
                }
            },
            expected: ProbeExpect {
                value: Some(1),
                ..ProbeExpect::default()
            },
        },
        FnCase {
            test_title: Some(
                "Rc handle pattern: one Rc<FnSource> registered as default source AND contents via handle clones; the kept handle registers more fns later"
                    .to_string(),
            ),
            run: || {
                let source = Rc::new(
                    FnSource::new().register(
                        "add",
                        &["a", "b"],
                        handler(|_ctx, args| {
                            Ok(entity_map! { "value" => args.get_i64("a").unwrap_or(0) + args.get_i64("b").unwrap_or(0) })
                        }),
                    ),
                );
                let runtime = DynRtNotebookRuntime::new();
                runtime.sources().register_default(source.clone());
                runtime.contents_registry().register_default(source.clone());
                runtime
                    .kernels()
                    .register_default(Rc::new(FnBackend::new().kernel));
                // first run through the shared default runtime
                let first = block_on(
                    runtime.run(&reference_fn("add", entity_map! { "a" => 1i64, "b" => 2i64 })),
                );
                // the kept handle still registers into the SAME shared registry
                source.registry().register(
                    "mul",
                    &["a", "b"],
                    handler(|_ctx, args| {
                        Ok(entity_map! { "value" => args.get_i64("a").unwrap_or(0) * args.get_i64("b").unwrap_or(0) })
                    }),
                );
                let second = block_on(
                    runtime.run(&reference_fn("mul", entity_map! { "a" => 3i64, "b" => 4i64 })),
                );
                Probe {
                    hook_log: vec![format!(
                        "first={}",
                        first.as_ref().ok().and_then(|r| r.get_i64("value")).unwrap_or(-1)
                    )],
                    value: second.as_ref().ok().and_then(|r| r.get_i64("value")),
                    ..empty_probe()
                }
            },
            expected: ProbeExpect {
                hook_log: Some(vec!["first=3".to_string()]),
                value: Some(12),
                ..ProbeExpect::default()
            },
        },
    ];

    let mut report = TestReport::new(
        "fn_runtime_cases",
        "Adapter suite for src/adapters/runtimes/fn_backend.rs: the in-program fn runtime",
    );
    for case in &test_data {
        let title = new_test_title!(case.test_title.clone());
        report.begin_case(title.clone());
        let probe = (case.run)();
        check(&mut report, &probe, &case.expected);
    }
    report.finish();
}

fn empty_probe() -> Probe {
    Probe {
        error: None,
        value: None,
        app: None,
        hook_log: Vec::new(),
        cell_contract: None,
        cell_fn: None,
        cell_has_handler: None,
        cell_args_a: None,
        kernel_id: None,
        source_id: None,
        descriptor_id: None,
        descriptor_kind: None,
        descriptor_contracts: Vec::new(),
        descriptor_languages: Vec::new(),
        prepared_kernel: None,
    }
}

// ---------------------------------------------------------------------------
// Streaming (ADR 0011 amendment 10): the fn kernel's `execute_events` override
// emits the result's `outputs` array as events, then the final Result.
// ---------------------------------------------------------------------------

#[test]
fn fn_kernel_streaming_events_cases() {
    type Case = (Option<String>, fn() -> Option<String>);
    let test_data: Vec<Case> = vec![
        (
            Some(
                "run_events streams the handler's outputs array (stream + execute_result) then the final Result — iopub-then-reply order"
                    .to_string(),
            ),
            || {
                use dyn_rt_notebook_runtime::adapters::sinks::collect::CollectSink;
                use dyn_rt_notebook_runtime::domain::ports::channel::OutputEvent;
                use dyn_rt_notebook_runtime::NotebookRuntime;
                let rt = FnBackend::new()
                    .register(
                        "streamy",
                        &[],
                        handler(|_ctx, _args| {
                            Ok(entity_map! {
                                "outputs" => vec![
                                    entity_map! { "output_type" => "stream".to_string(), "name" => "stdout".to_string(), "text" => "hello\n".to_string() },
                                    entity_map! { "output_type" => "execute_result".to_string(), "data" => entity_map! { "text/plain" => "42".to_string() } },
                                ],
                                "value" => 42i64,
                            })
                        }),
                    )
                    .into_runtime();
                let (sink, log) = CollectSink::new();
                let out = block_on(rt.run_events(&reference_fn("streamy", entity_map! {}), &sink))
                    .ok()?;
                if out.get_i64("value") != Some(42) {
                    return Some("final result wrong".to_string());
                }
                let events = log.borrow();
                if events.len() != 3 {
                    return Some(format!("events = {}", events.len()));
                }
                match &events[0] {
                    OutputEvent::Stream { name, text } if name == "stdout" && text == "hello\n" => {}
                    other => return Some(format!("event0 = {other:?}")),
                }
                match &events[1] {
                    OutputEvent::Result { data } if data.get_str("text/plain") == Some("42") => {}
                    other => return Some(format!("event1 = {other:?}")),
                }
                match &events[2] {
                    OutputEvent::Result { data } if data.get_i64("value") == Some(42) => {}
                    other => return Some(format!("event2 = {other:?}")),
                }
                None
            },
        ),
        (
            Some("a handler result without outputs streams exactly one Result event (the default shape)".to_string()),
            || {
                use dyn_rt_notebook_runtime::adapters::sinks::collect::CollectSink;
                use dyn_rt_notebook_runtime::domain::ports::channel::OutputEvent;
                use dyn_rt_notebook_runtime::NotebookRuntime;
                let rt = FnBackend::new()
                    .register("plain", &[], handler(|_ctx, _args| Ok(entity_map! { "value" => 1i64 })))
                    .into_runtime();
                let (sink, log) = CollectSink::new();
                block_on(rt.run_events(&reference_fn("plain", entity_map! {}), &sink)).ok()?;
                let events = log.borrow();
                if events.len() != 1 {
                    return Some(format!("events = {}", events.len()));
                }
                match &events[0] {
                    OutputEvent::Result { data } if data.get_i64("value") == Some(1) => None,
                    other => Some(format!("event0 = {other:?}")),
                }
            },
        ),
    ];
    let mut report = TestReport::new(
        "fn_kernel_streaming_events_cases",
        "FnKernel::execute_events override + NotebookRuntime::run_events (src/adapters/kernels/fn_kernel.rs, src/domain/ports/{dispatcher,runtime}.rs)",
    );
    for (title, check) in &test_data {
        let title = new_test_title!(title.clone());
        report.begin_case(title.clone());
        match check() {
            None => report.pass(title.clone()),
            Some(reason) => report.fail_case(reason),
        }
    }
    report.finish();
}
