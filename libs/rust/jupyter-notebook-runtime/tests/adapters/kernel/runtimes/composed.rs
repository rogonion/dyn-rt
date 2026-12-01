//! Adapter suite for `src/adapters/runtimes/composed.rs` (ADR 0004/0009):
//! the reference `NotebookRuntime` provider (`ComposedNotebookRuntime`) —
//! `run` = locate → cell_executor.execute_cell (one cell), `prepare` = the
//! cheap executability check — over the testkit fakes (including a mock
//! dispatcher driving hooks + a DAG flow itself).

use std::cell::RefCell;
use std::rc::Rc;

use dyn_rt_jupyter_notebook_runtime::adapters::block_on::block_on;
use dyn_rt_jupyter_notebook_runtime::adapters::kernel::hooks::hooks_entity;
use dyn_rt_jupyter_notebook_runtime::adapters::kernel::keys::{
    CTX_CELL, CTX_DISPATCHER_LAST_CELL, CTX_RUN,
};
use dyn_rt_jupyter_notebook_runtime::adapters::kernel::kind::ExecutionKind;
use dyn_rt_jupyter_notebook_runtime::adapters::kernel::runtimes::ComposedNotebookRuntime;
use dyn_rt_jupyter_notebook_runtime::adapters::kernel::runtimes::testkit::{
    Handler, MockKernel, MockLocator, TestkitError, handler, recording_handler,
};
use dyn_rt_jupyter_notebook_runtime::domain::wire::{
    CELL_ID, CELL_METADATA, CELL_SOURCE, CELL_TYPE, DYNRT_ARGS, DYNRT_CONTRACT, DYNRT_FN,
    DYNRT_KERNEL, DYNRT_METADATA,
};
use dyn_rt_jupyter_notebook_runtime::{
    Context, EntityMap, KernelDispatcherError, NotebookRuntime, NotebookRuntimeError, async_trait,
    box_reflect, entity_map, kernel_id_of, set_dynrt,
};
use dyn_rt_reflect::{Reflect, as_sequence};
use dyn_rt_test_support::{TestReport, new_test_title};

// ---------------------------------------------------------------------------
// Cell builders and case plumbing
// ---------------------------------------------------------------------------

fn reference(notebook: &str, cell: &str) -> EntityMap {
    entity_map! {
        "notebook" => notebook.to_string(),
        "cell" => cell.to_string(),
    }
}

fn cell_with_dynrt(id: &str, source: &str, dynrt: EntityMap) -> EntityMap {
    let mut metadata = EntityMap::new();
    metadata.insert(DYNRT_METADATA, box_reflect(dynrt));
    entity_map! {
        CELL_TYPE => "code".to_string(),
        CELL_ID => id.to_string(),
        CELL_SOURCE => source.to_string(),
        CELL_METADATA => metadata,
    }
}

/// A script-kind cell (foreign-context execution; contract = "script").
fn script_cell(id: &str) -> EntityMap {
    cell_with_dynrt(
        id,
        &format!("print({id})"),
        entity_map! { DYNRT_CONTRACT => "script".to_string() },
    )
}

/// A callable-kind cell (same-program execution; contract = "fn" + slug + args).
fn callable_cell(id: &str, slug: &str, args: EntityMap) -> EntityMap {
    cell_with_dynrt(
        id,
        "",
        entity_map! {
            DYNRT_CONTRACT => "fn".to_string(),
            DYNRT_FN => slug.to_string(),
            DYNRT_ARGS => args,
        },
    )
}

/// A hook cell: a callable cell the adapter executes through the kernel.
fn hook_cell(slug: &str) -> EntityMap {
    callable_cell("hook", slug, entity_map! {})
}

fn stream_item(name: &str) -> EntityMap {
    entity_map! {
        "output_type" => "stream".to_string(),
        "name" => name.to_string(),
        "text" => format!("out-{name}"),
    }
}

/// A handler that records the `dynrt:dispatcher.last_cell` id it sees in the ctx.
struct SnoopLastCell {
    log: Rc<RefCell<Vec<String>>>,
}

#[async_trait(?Send)]
impl Handler for SnoopLastCell {
    async fn call(
        &self,
        ctx: &dyn Context,
        _args: &EntityMap,
    ) -> Result<EntityMap, KernelDispatcherError> {
        let last = ctx
            .get(CTX_DISPATCHER_LAST_CELL, None)
            .await
            .ok()
            .and_then(|v| v.reflect_as_any().downcast_ref::<EntityMap>().cloned())
            .and_then(|c| c.get_str(CELL_ID).map(|s| s.to_string()));
        self.log
            .borrow_mut()
            .push(last.unwrap_or_else(|| "<none>".to_string()));
        Ok(EntityMap::new())
    }
}

fn snoop_last_cell(log: Rc<RefCell<Vec<String>>>) -> Box<dyn Handler> {
    Box::new(SnoopLastCell { log })
}

/// A handler that records `dynrt:cell` / `dynrt:run` as seen in the ctx.
struct CtxSnoop {
    log: Rc<RefCell<Vec<String>>>,
}

#[async_trait(?Send)]
impl Handler for CtxSnoop {
    async fn call(
        &self,
        ctx: &dyn Context,
        _args: &EntityMap,
    ) -> Result<EntityMap, KernelDispatcherError> {
        let cell_id = ctx
            .get(CTX_CELL, None)
            .await
            .ok()
            .and_then(|v| v.reflect_as_any().downcast_ref::<EntityMap>().cloned())
            .and_then(|c| c.get_str(CELL_ID).map(|s| s.to_string()));
        let run = ctx
            .get(CTX_RUN, None)
            .await
            .ok()
            .and_then(|v| v.reflect_as_any().downcast_ref::<EntityMap>().cloned());
        let run_id_ok = run
            .as_ref()
            .and_then(|r| r.get_str("run_id"))
            .is_some_and(|id| id.starts_with("run-"));
        let depth = run.as_ref().and_then(|r| r.get_i64("depth"));
        self.log
            .borrow_mut()
            .push(format!("cell={}", cell_id.unwrap_or_default()));
        self.log
            .borrow_mut()
            .push(format!("run_id_prefix={run_id_ok}"));
        self.log
            .borrow_mut()
            .push(format!("depth={}", depth.unwrap_or(-1)));
        Ok(entity_map! { "ok" => true })
    }
}

/// What one runtime case observes after a run.
struct Probe {
    error: Option<NotebookRuntimeError>,
    outputs_len: Option<usize>,
    result_value: Option<i64>,
    result_wrapped: Option<bool>,
    result_x: Option<i64>,
    executions: Vec<String>,
    hook_log: Vec<String>,
    snoop_log: Vec<String>,
    args_log: Vec<String>,
}

impl Probe {
    fn new(
        outcome: Result<EntityMap, NotebookRuntimeError>,
        executions: Rc<RefCell<Vec<String>>>,
        hook_log: Rc<RefCell<Vec<String>>>,
        snoop_log: Rc<RefCell<Vec<String>>>,
        args_log: Rc<RefCell<Vec<String>>>,
    ) -> Probe {
        let (result, error) = match outcome {
            Ok(result) => (Some(result), None),
            Err(error) => (None, Some(error)),
        };
        Probe {
            error,
            outputs_len: result
                .as_ref()
                .and_then(|r| r.get("outputs"))
                .and_then(as_sequence)
                .map(|seq| seq.reflect_length()),
            result_value: result.as_ref().and_then(|r| r.get_i64("value")),
            result_wrapped: result
                .as_ref()
                .and_then(|r| r.get("wrapped"))
                .and_then(|v| v.reflect_scalar_bool()),
            result_x: result.as_ref().and_then(|r| r.get_i64("x")),
            executions: executions.borrow().clone(),
            hook_log: hook_log.borrow().clone(),
            snoop_log: snoop_log.borrow().clone(),
            args_log: args_log.borrow().clone(),
        }
    }
}

/// What a case expects to observe.
#[derive(Default)]
struct Expected {
    error_contains: Option<String>,
    outputs_len: Option<usize>,
    result_value: Option<i64>,
    result_wrapped: Option<bool>,
    result_x: Option<i64>,
    executions: Option<Vec<String>>,
    hook_log: Option<Vec<String>>,
    snoop_log: Option<Vec<String>>,
    args_log: Option<Vec<String>>,
}

struct RuntimeCase {
    test_title: Option<String>,
    run: fn() -> Probe,
    expected: Expected,
}

fn check(report: &mut TestReport, probe: &Probe, expected: &Expected) {
    match (&probe.error, &expected.error_contains) {
        (Some(err), Some(want)) => {
            if !err.to_string().contains(want.as_str()) {
                report.fail_case(format!("error: expected to contain {want:?}, got {err}"));
            }
        }
        (Some(err), None) => report.fail_case(format!("unexpected error: {err}")),
        (None, Some(want)) => {
            report.fail_case(format!("expected error containing {want:?}, got Ok"))
        }
        (None, None) => {}
    }
    if let Some(want) = expected.outputs_len {
        if probe.outputs_len != Some(want) {
            report.fail_case(format!(
                "outputs len: expected Some({want}), got {:?}",
                probe.outputs_len
            ));
        }
    }
    if let Some(want) = expected.result_value {
        if probe.result_value != Some(want) {
            report.fail_case(format!(
                "value: expected Some({want}), got {:?}",
                probe.result_value
            ));
        }
    }
    if let Some(want) = expected.result_wrapped {
        if probe.result_wrapped != Some(want) {
            report.fail_case(format!(
                "wrapped: expected Some({want}), got {:?}",
                probe.result_wrapped
            ));
        }
    }
    if let Some(want) = expected.result_x {
        if probe.result_x != Some(want) {
            report.fail_case(format!(
                "x: expected Some({want}), got {:?}",
                probe.result_x
            ));
        }
    }
    if let Some(want) = &expected.executions {
        if &probe.executions != want {
            report.fail_case(format!(
                "executions: expected {want:?}, got {:?}",
                probe.executions
            ));
        }
    }
    if let Some(want) = &expected.hook_log {
        if &probe.hook_log != want {
            report.fail_case(format!(
                "hook_log: expected {want:?}, got {:?}",
                probe.hook_log
            ));
        }
    }
    if let Some(want) = &expected.snoop_log {
        if &probe.snoop_log != want {
            report.fail_case(format!(
                "snoop_log: expected {want:?}, got {:?}",
                probe.snoop_log
            ));
        }
    }
    if let Some(want) = &expected.args_log {
        if &probe.args_log != want {
            report.fail_case(format!(
                "args_log: expected {want:?}, got {:?}",
                probe.args_log
            ));
        }
    }
}

// ---------------------------------------------------------------------------
// The runtime case table
// ---------------------------------------------------------------------------

fn empty_log() -> Rc<RefCell<Vec<String>>> {
    Rc::new(RefCell::new(Vec::new()))
}

#[test]
fn runtime_cases() {
    let test_data: Vec<RuntimeCase> = vec![
        RuntimeCase {
            test_title: Some(
                "script cell executes exactly once and returns the nbformat-keyed outputs entity (no hooks in ctx)"
                    .to_string(),
            ),
            run: || {
                let mut locator = MockLocator::new();
                locator.add("nb", "c1", script_cell("c1"));
                let kernel = MockKernel::new()
                    .with_script_outputs("c1", vec![stream_item("a"), stream_item("b")]);
                let executions = kernel.executions.clone();
                let runtime = ComposedNotebookRuntime::new(locator, kernel);
                let reference = reference("nb", "c1");
                let outcome = block_on(runtime.run(&reference));
                Probe::new(outcome, executions, empty_log(), empty_log(), empty_log())
            },
            expected: Expected {
                outputs_len: Some(2),
                executions: Some(vec!["c1".to_string()]),
                ..Expected::default()
            },
        },
        RuntimeCase {
            test_title: Some(
                "callable cell dispatches on metadata.dynrt.fn slug and returns the handler result"
                    .to_string(),
            ),
            run: || {
                let args_log = empty_log();
                let log = args_log.clone();
                let add = handler(move |_ctx, args| {
                    let a = args.get_i64("a").unwrap_or(0);
                    let b = args.get_i64("b").unwrap_or(0);
                    log.borrow_mut().push(format!("a={a},b={b}"));
                    Ok(entity_map! { "value" => a + b })
                });
                let mut locator = MockLocator::new();
                locator.add("nb", "add", callable_cell("add", "add", entity_map! { "a" => 1i64, "b" => 2i64 }));
                let kernel = MockKernel::new().with_handler("add", add);
                let executions = kernel.executions.clone();
                let runtime = ComposedNotebookRuntime::new(locator, kernel);
                let reference = reference("nb", "add");
                let outcome = block_on(runtime.run(&reference));
                Probe::new(outcome, executions, empty_log(), empty_log(), args_log)
            },
            expected: Expected {
                result_value: Some(3),
                args_log: Some(vec!["a=1,b=2".to_string()]),
                executions: Some(vec!["add".to_string()]),
                ..Expected::default()
            },
        },
        RuntimeCase {
            test_title: Some("run_with_args embeds args at metadata.dynrt.args".to_string()),
            run: || {
                let mut locator = MockLocator::new();
                locator.add("nb", "get", callable_cell("get", "get", entity_map! {}));
                let kernel = MockKernel::new().with_handler(
                    "get",
                    handler(|_ctx, args| Ok(entity_map! { "x" => args.get_i64("x").unwrap_or(-1) })),
                );
                let executions = kernel.executions.clone();
                let runtime = ComposedNotebookRuntime::new(locator, kernel);
                let reference = reference("nb", "get");
                let args = entity_map! { "x" => 9i64 };
                let outcome = block_on(runtime.run_with_args(&reference, &args));
                Probe::new(outcome, executions, empty_log(), empty_log(), empty_log())
            },
            expected: Expected {
                result_x: Some(9),
                ..Expected::default()
            },
        },
        RuntimeCase {
            test_title: Some(
                "hooks from dynrt:hooks drive begin/output/end around execute; a non-empty output result replaces the result"
                    .to_string(),
            ),
            run: || {
                let hook_log = empty_log();
                let kernel = MockKernel::new()
                    .with_script_outputs("c1", vec![stream_item("a")])
                    .with_handler("hook.begin", recording_handler(hook_log.clone(), "begin", None))
                    .with_handler(
                        "hook.output",
                        recording_handler(hook_log.clone(), "output", Some(entity_map! { "wrapped" => true })),
                    )
                    .with_handler("hook.end", recording_handler(hook_log.clone(), "end", None))
                    .with_hooks(hooks_entity(
                        Some(hook_cell("hook.begin")),
                        Some(hook_cell("hook.output")),
                        Some(hook_cell("hook.end")),
                    ));
                let executions = kernel.executions.clone();
                let mut locator = MockLocator::new();
                locator.add("nb", "c1", script_cell("c1"));
                let runtime = ComposedNotebookRuntime::new(locator, kernel);
                let reference = reference("nb", "c1");
                let outcome = block_on(runtime.run(&reference));
                Probe::new(outcome, executions, hook_log, empty_log(), empty_log())
            },
            expected: Expected {
                hook_log: Some(vec![
                    "begin".to_string(),
                    "output(input)".to_string(),
                    "end".to_string(),
                ]),
                result_wrapped: Some(true),
                executions: Some(vec!["c1".to_string()]), // hook cells are excluded from lineage
                ..Expected::default()
            },
        },
        RuntimeCase {
            test_title: Some("an output hook returning an empty entity keeps the original result".to_string()),
            run: || {
                let hook_log = empty_log();
                let kernel = MockKernel::new()
                    .with_script_outputs("c1", vec![stream_item("a")])
                    .with_handler("hook.output", recording_handler(hook_log.clone(), "output", None))
                    .with_hooks(hooks_entity(None, Some(hook_cell("hook.output")), None));
                let executions = kernel.executions.clone();
                let mut locator = MockLocator::new();
                locator.add("nb", "c1", script_cell("c1"));
                let runtime = ComposedNotebookRuntime::new(locator, kernel);
                let reference = reference("nb", "c1");
                let outcome = block_on(runtime.run(&reference));
                Probe::new(outcome, executions, hook_log, empty_log(), empty_log())
            },
            expected: Expected {
                outputs_len: Some(1),
                hook_log: Some(vec!["output(input)".to_string()]),
                ..Expected::default()
            },
        },
        RuntimeCase {
            test_title: Some(
                "a callable handler reads dynrt:cell and dynrt:run from its per-cell context".to_string(),
            ),
            run: || {
                let snoop_log = empty_log();
                let snoop = CtxSnoop { log: snoop_log.clone() };
                let kernel = MockKernel::new().with_handler("snoop", Box::new(snoop));
                let executions = kernel.executions.clone();
                let mut locator = MockLocator::new();
                locator.add("nb", "main", callable_cell("main", "snoop", entity_map! {}));
                let runtime = ComposedNotebookRuntime::new(locator, kernel);
                let reference = reference("nb", "main");
                let outcome = block_on(runtime.run(&reference));
                Probe::new(outcome, executions, empty_log(), snoop_log, empty_log())
            },
            expected: Expected {
                snoop_log: Some(vec![
                    "cell=main".to_string(),
                    "run_id_prefix=true".to_string(),
                    "depth=0".to_string(),
                ]),
                executions: Some(vec!["main".to_string()]),
                ..Expected::default()
            },
        },
        RuntimeCase {
            test_title: Some(
                "a mock dispatcher drives a 3-cell DAG flow underneath one run; hooks see dynrt:dispatcher.last_cell lineage"
                    .to_string(),
            ),
            run: || {
                let snoop_log = empty_log();
                let kernel = MockKernel::new()
                    .with_script_outputs("c1", vec![stream_item("1")])
                    .with_script_outputs("c2", vec![stream_item("2")])
                    .with_script_outputs("c3", vec![stream_item("3")])
                    .with_flow(vec![script_cell("c1"), script_cell("c2"), script_cell("c3")])
                    .with_handler("hook.snoop", snoop_last_cell(snoop_log.clone()))
                    .with_hooks(hooks_entity(Some(hook_cell("hook.snoop")), None, None));
                let executions = kernel.executions.clone();
                let mut locator = MockLocator::new();
                locator.add("nb", "c1", script_cell("c1"));
                let runtime = ComposedNotebookRuntime::new(locator, kernel);
                let reference = reference("nb", "c1");
                let outcome = block_on(runtime.run(&reference));
                Probe::new(outcome, executions, empty_log(), snoop_log, empty_log())
            },
            expected: Expected {
                outputs_len: Some(3), // outputs aggregated across the flow
                executions: Some(vec!["c1".to_string(), "c2".to_string(), "c3".to_string()]),
                // at begin of c1 no cell has run; at begin of c2 last_cell is c1; etc.
                snoop_log: Some(vec!["<none>".to_string(), "c1".to_string(), "c2".to_string()]),
                ..Expected::default()
            },
        },
        RuntimeCase {
            test_title: Some("a flow deeper than max_depth fails with the adapter-owned BudgetExceeded error".to_string()),
            run: || {
                let kernel = MockKernel::new()
                    .with_script_outputs("c1", vec![stream_item("1")])
                    .with_script_outputs("c2", vec![stream_item("2")])
                    .with_script_outputs("c3", vec![stream_item("3")])
                    .with_flow(vec![script_cell("c1"), script_cell("c2"), script_cell("c3")])
                    .with_max_depth(1);
                let executions = kernel.executions.clone();
                let mut locator = MockLocator::new();
                locator.add("nb", "c1", script_cell("c1"));
                let runtime = ComposedNotebookRuntime::new(locator, kernel);
                let reference = reference("nb", "c1");
                let outcome = block_on(runtime.run(&reference));
                Probe::new(outcome, executions, empty_log(), empty_log(), empty_log())
            },
            expected: Expected {
                error_contains: Some("cell executor error: dispatcher error: adapter error: budget exceeded: max depth 1".to_string()),
                executions: Some(vec!["c1".to_string()]),
                ..Expected::default()
            },
        },
        RuntimeCase {
            test_title: Some("an unserved execution kind is an explicit unsupported_signature, never a fallback".to_string()),
            run: || {
                let kernel = MockKernel::new().serving(&[ExecutionKind::Callable]);
                let executions = kernel.executions.clone();
                let mut locator = MockLocator::new();
                locator.add("nb", "c1", script_cell("c1"));
                let runtime = ComposedNotebookRuntime::new(locator, kernel);
                let reference = reference("nb", "c1");
                let outcome = block_on(runtime.run(&reference));
                Probe::new(outcome, executions, empty_log(), empty_log(), empty_log())
            },
            expected: Expected {
                error_contains: Some("cell executor error: dispatcher error: adapter error: unsupported signature: script".to_string()),
                ..Expected::default()
            },
        },
        RuntimeCase {
            test_title: Some("a callable cell with an unknown fn slug is KernelDispatcherError::NotFound".to_string()),
            run: || {
                let kernel = MockKernel::new();
                let executions = kernel.executions.clone();
                let mut locator = MockLocator::new();
                locator.add("nb", "x", callable_cell("x", "nope", entity_map! {}));
                let runtime = ComposedNotebookRuntime::new(locator, kernel);
                let reference = reference("nb", "x");
                let outcome = block_on(runtime.run(&reference));
                Probe::new(outcome, executions, empty_log(), empty_log(), empty_log())
            },
            expected: Expected {
                error_contains: Some("cell executor error: dispatcher error: not found".to_string()),
                ..Expected::default()
            },
        },
        RuntimeCase {
            test_title: Some("a script execution failure propagates as NotebookRuntimeError::Dispatcher".to_string()),
            run: || {
                let kernel = MockKernel::new().with_script_error("c1", TestkitError::Execute("boom".to_string()));
                let executions = kernel.executions.clone();
                let mut locator = MockLocator::new();
                locator.add("nb", "c1", script_cell("c1"));
                let runtime = ComposedNotebookRuntime::new(locator, kernel);
                let reference = reference("nb", "c1");
                let outcome = block_on(runtime.run(&reference));
                Probe::new(outcome, executions, empty_log(), empty_log(), empty_log())
            },
            expected: Expected {
                error_contains: Some("cell executor error: dispatcher error: adapter error: execution failed: boom".to_string()),
                ..Expected::default()
            },
        },
        RuntimeCase {
            test_title: Some("a locator miss propagates as NotebookRuntimeError::Locator".to_string()),
            run: || {
                let kernel = MockKernel::new();
                let executions = kernel.executions.clone();
                let locator = MockLocator::new();
                let runtime = ComposedNotebookRuntime::new(locator, kernel);
                let reference = reference("nb", "missing");
                let outcome = block_on(runtime.run(&reference));
                Probe::new(outcome, executions, empty_log(), empty_log(), empty_log())
            },
            expected: Expected {
                error_contains: Some("reference not found: nb/missing".to_string()),
                ..Expected::default()
            },
        },
        RuntimeCase {
            test_title: Some("a failing hook cell aborts the run (hooks are adapter-driven, so the error surfaces at the kernel stage)".to_string()),
            run: || {
                let kernel = MockKernel::new()
                    .with_script_outputs("c1", vec![stream_item("a")])
                    .with_handler(
                        "hook.output",
                        handler(|_ctx, _args| Err(KernelDispatcherError::ExecutionFailed("hook boom".to_string()))),
                    )
                    .with_hooks(hooks_entity(None, Some(hook_cell("hook.output")), None));
                let executions = kernel.executions.clone();
                let mut locator = MockLocator::new();
                locator.add("nb", "c1", script_cell("c1"));
                let runtime = ComposedNotebookRuntime::new(locator, kernel);
                let reference = reference("nb", "c1");
                let outcome = block_on(runtime.run(&reference));
                Probe::new(outcome, executions, empty_log(), empty_log(), empty_log())
            },
            expected: Expected {
                error_contains: Some(
                    "cell executor error: dispatcher error: execution failed: hook boom".to_string(),
                ),
                ..Expected::default()
            },
        },
    ];

    let mut report = TestReport::new(
        "runtime_cases",
        "Adapter suite for src/adapters/runtimes/composed.rs: the reference NotebookRuntime provider (ComposedNotebookRuntime) over testkit fakes",
    );
    for case in &test_data {
        let title = new_test_title!(case.test_title.clone());
        report.begin_case(title.clone());
        let probe = (case.run)();
        check(&mut report, &probe, &case.expected);
    }
    report.finish();
}

// ---------------------------------------------------------------------------
// prepare_cases: NotebookRuntime::prepare — the cheap resolution check
// ---------------------------------------------------------------------------

/// What one prepare case observes: resolved kernel id, error, executions.
struct PrepareProbe {
    error: Option<String>,
    prepared_kernel: Option<String>,
    executions: Vec<String>,
}

struct PrepareCase {
    test_title: Option<String>,
    run: fn() -> PrepareProbe,
    expected_kernel: Option<String>,
    expected_error_contains: Option<String>,
    expected_executions: Vec<String>,
}

#[test]
fn prepare_cases() {
    let test_data: Vec<PrepareCase> = vec![
        PrepareCase {
            test_title: Some(
                "prepare resolves the kernel (metadata.dynrt.kernel = mock) WITHOUT executing"
                    .to_string(),
            ),
            run: || {
                let mut locator = MockLocator::new();
                locator.add("nb", "c1", script_cell("c1"));
                let kernel = MockKernel::new().with_script_outputs("c1", vec![stream_item("a")]);
                let executions = kernel.executions.clone();
                let runtime = ComposedNotebookRuntime::new(locator, kernel);
                let outcome = block_on(runtime.prepare(&reference("nb", "c1")));
                match outcome {
                    Ok(prepared) => PrepareProbe {
                        error: None,
                        prepared_kernel: kernel_id_of(&prepared.cell).map(|s| s.to_string()),
                        executions: executions.borrow().clone(),
                    },
                    Err(error) => PrepareProbe {
                        error: Some(error.to_string()),
                        prepared_kernel: None,
                        executions: executions.borrow().clone(),
                    },
                }
            },
            expected_kernel: Some("mock".to_string()),
            expected_error_contains: None,
            expected_executions: Vec::new(),
        },
        PrepareCase {
            test_title: Some(
                "prepare on a cell hinting at an unknown kernel is NotFound (not executable here)"
                    .to_string(),
            ),
            run: || {
                let mut cell = script_cell("c1");
                set_dynrt(&mut cell, DYNRT_KERNEL, box_reflect("python".to_string()));
                let mut locator = MockLocator::new();
                locator.add("nb", "c1", cell);
                let kernel = MockKernel::new();
                let executions = kernel.executions.clone();
                let runtime = ComposedNotebookRuntime::new(locator, kernel);
                let outcome = block_on(runtime.prepare(&reference("nb", "c1")));
                match outcome {
                    Ok(prepared) => PrepareProbe {
                        error: None,
                        prepared_kernel: kernel_id_of(&prepared.cell).map(|s| s.to_string()),
                        executions: executions.borrow().clone(),
                    },
                    Err(error) => PrepareProbe {
                        error: Some(error.to_string()),
                        prepared_kernel: None,
                        executions: executions.borrow().clone(),
                    },
                }
            },
            expected_kernel: None,
            expected_error_contains: Some(
                "cell executor error: dispatcher error: not found: cell requests kernel \"python\""
                    .to_string(),
            ),
            expected_executions: Vec::new(),
        },
        PrepareCase {
            test_title: Some(
                "prepare propagates a locator miss without touching the dispatcher".to_string(),
            ),
            run: || {
                let kernel = MockKernel::new();
                let executions = kernel.executions.clone();
                let locator = MockLocator::new();
                let runtime = ComposedNotebookRuntime::new(locator, kernel);
                let outcome = block_on(runtime.prepare(&reference("nb", "missing")));
                match outcome {
                    Ok(prepared) => PrepareProbe {
                        error: None,
                        prepared_kernel: kernel_id_of(&prepared.cell).map(|s| s.to_string()),
                        executions: executions.borrow().clone(),
                    },
                    Err(error) => PrepareProbe {
                        error: Some(error.to_string()),
                        prepared_kernel: None,
                        executions: executions.borrow().clone(),
                    },
                }
            },
            expected_kernel: None,
            expected_error_contains: Some("reference not found: nb/missing".to_string()),
            expected_executions: Vec::new(),
        },
    ];

    let mut report = TestReport::new(
        "prepare_cases",
        "NotebookRuntime::prepare (default over ComposedNotebookRuntime): locate + prepare_cell only — the executability check",
    );
    for case in &test_data {
        let title = new_test_title!(case.test_title.clone());
        report.begin_case(title.clone());
        let probe = (case.run)();
        match (&probe.error, &case.expected_error_contains) {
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
        if probe.prepared_kernel != case.expected_kernel {
            report.fail_case(format!(
                "prepared kernel: expected {:?}, got {:?}",
                case.expected_kernel, probe.prepared_kernel
            ));
        }
        if probe.executions != case.expected_executions {
            report.fail_case(format!(
                "executions: expected {:?}, got {:?}",
                case.expected_executions, probe.executions
            ));
        }
    }
    report.finish();
}
