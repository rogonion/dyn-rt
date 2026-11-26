//! Application suite for the runner module (ADR 0004/0009):
//! tests/application.rs mirrors src/application.rs — the `Runner` dispatcher
//! (locate → dispatch on execution kind → call the kernel model method) over
//! the testkit fakes. The runner tracks nothing, so cases assert only the
//! outcome and what the ADAPTERS recorded themselves (hooks driven, last
//! cell, hook results).

use dyn_rt_runner::adapters::block_on::block_on;
use dyn_rt_runner::adapters::runners::testkit::{
    MockHook, MockKernel, MockKernelEntry, MockLocator, MockStream,
};
use dyn_rt_runner::{
    CallbackError, EntityMap, ExecutionKind, Hooks, Kernel, KernelError, RunOutput, Runner,
    RunnerError, entity_map,
};
use dyn_rt_test_support::{TestReport, new_test_title};

// ---------------------------------------------------------------------------
// Case table plumbing
// ---------------------------------------------------------------------------

/// What one runner case observes after a run.
struct RunnerOutcome {
    kind: Option<&'static str>,
    error: Option<RunnerError>,
    stream_items: Vec<EntityMap>,
    result_value: Option<i64>,
    kernel_slug: Option<String>,
    last_cell_source: Option<String>,
    hook_results_len: usize,
    hook_calls: Vec<String>,
}

/// What a case expects to observe.
#[derive(Default)]
struct Expected {
    error_contains: Option<String>,
    kind: Option<&'static str>, // "stream" | "result"
    stream_items_len: Option<usize>,
    result_value: Option<i64>,
    kernel_slug: Option<String>,
    last_cell_source: Option<String>,
    hook_results_len: Option<usize>,
    hook_calls_contain: Vec<String>,
}

struct RunnerCase {
    test_title: Option<String>,
    run: fn() -> RunnerOutcome,
    expected: Expected,
}

fn reference(notebook: &str, cell: &str) -> EntityMap {
    entity_map! {
        "notebook" => notebook.to_string(),
        "cell" => cell.to_string(),
    }
}

/// A script-kind cell (foreign-context execution; entry.contract = "script").
fn script_cell(kernel_hint: Option<&str>) -> EntityMap {
    let mut cell = entity_map! {
        "cell_type" => "code".to_string(),
        "source" => "print(1)".to_string(),
        "entry" => entity_map! { "contract" => "script".to_string() },
    };
    if let Some(slug) = kernel_hint {
        cell.insert("kernel", dyn_rt_runner::box_reflect(slug.to_string()));
    }
    cell
}

/// A callable-kind cell (same-program execution; entry.contract = "fn").
fn callable_cell() -> EntityMap {
    entity_map! {
        "cell_type" => "code".to_string(),
        "source" => "".to_string(),
        "entry" => entity_map! { "contract" => "fn".to_string(), "symbol" => "add".to_string() },
    }
}

fn stream_item(name: &str) -> EntityMap {
    entity_map! {
        "output_type" => "stream".to_string(),
        "name" => name.to_string(),
        "text" => format!("out-{name}"),
    }
}

/// Build the runner from fakes, run `reference` with the given hooks, and
/// collect the outcome plus what the kernel recorded (`Runner` fields are
/// pub). A `stream` output is drained by the case itself.
fn drive(
    locator: MockLocator,
    kernel: MockKernel,
    reference: EntityMap,
    hooks: Option<Hooks>,
) -> RunnerOutcome {
    let runner = Runner::new(locator, kernel);
    let args = entity_map! {};
    let outcome = block_on(runner.run(&reference, &args, hooks.as_ref()));
    let (kind, error, stream_items, result_value, kernel_slug) = match outcome {
        Ok(RunOutput::Stream(mut execution)) => {
            let slug = execution.descriptor.get_str("slug").map(|s| s.to_string());
            let mut items = Vec::new();
            while let Some(item) = block_on(execution.stream.next()) {
                items.push(item);
            }
            (Some("stream"), None, items, None, slug)
        }
        Ok(RunOutput::Result(entity)) => (
            Some("result"),
            None,
            Vec::new(),
            entity.get_i64("value"),
            None,
        ),
        Err(error) => (None, Some(error), Vec::new(), None, None),
    };
    RunnerOutcome {
        kind,
        error,
        stream_items,
        result_value,
        kernel_slug,
        last_cell_source: runner
            .kernel
            .last_cell()
            .and_then(|cell| cell.get_str("source").map(|s| s.to_string())),
        hook_results_len: runner.kernel.hook_results.borrow().len(),
        hook_calls: runner.kernel.hook_calls.borrow().clone(),
    }
}

fn check(report: &mut TestReport, outcome: &RunnerOutcome, expected: &Expected) {
    match (&outcome.error, &expected.error_contains) {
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
    if let Some(want) = expected.kind {
        if outcome.kind != Some(want) {
            report.fail_case(format!(
                "run kind: expected {want:?}, got {:?}",
                outcome.kind
            ));
        }
    }
    if let Some(want) = expected.stream_items_len {
        if outcome.stream_items.len() != want {
            report.fail_case(format!(
                "stream items: expected {want}, got {}",
                outcome.stream_items.len()
            ));
        }
    }
    if let Some(want) = expected.result_value {
        if outcome.result_value != Some(want) {
            report.fail_case(format!(
                "result value: expected Some({want}), got {:?}",
                outcome.result_value
            ));
        }
    }
    if let Some(want) = &expected.kernel_slug {
        if outcome.kernel_slug.as_deref() != Some(want.as_str()) {
            report.fail_case(format!(
                "kernel slug: expected {want:?}, got {:?}",
                outcome.kernel_slug
            ));
        }
    }
    if let Some(want) = &expected.last_cell_source {
        if outcome.last_cell_source.as_deref() != Some(want.as_str()) {
            report.fail_case(format!(
                "last_cell source: expected {want:?}, got {:?}",
                outcome.last_cell_source
            ));
        }
    }
    if let Some(want) = expected.hook_results_len {
        if outcome.hook_results_len != want {
            report.fail_case(format!(
                "hook results: expected {want}, got {}",
                outcome.hook_results_len
            ));
        }
    }
    for want in &expected.hook_calls_contain {
        if !outcome.hook_calls.iter().any(|c| c == want) {
            report.fail_case(format!(
                "hook calls: expected one {want:?}, got {:?}",
                outcome.hook_calls
            ));
        }
    }
}

// ---------------------------------------------------------------------------
// The runner case table
// ---------------------------------------------------------------------------

#[test]
fn runner_cases() {
    let test_data: Vec<RunnerCase> = vec![
        RunnerCase {
            test_title: Some("script model without hooks returns the raw stream".to_string()),
            run: || {
                let mut locator = MockLocator::new();
                locator.add("nb", "c1", script_cell(None));
                let kernel = MockKernel::new(vec![MockKernelEntry::streaming(
                    "default",
                    vec![stream_item("a"), stream_item("b")],
                )]);
                drive(locator, kernel, reference("nb", "c1"), None)
            },
            expected: Expected {
                stream_items_len: Some(2),
                kernel_slug: Some("default".to_string()),
                last_cell_source: Some("print(1)".to_string()),
                ..Expected::default()
            },
        },
        RunnerCase {
            test_title: Some(
                "script model with an output hook: the kernel drives begin/output/end and drains the stream".to_string(),
            ),
            run: || {
                let mut locator = MockLocator::new();
                locator.add("nb", "c1", script_cell(None));
                let kernel = MockKernel::new(vec![MockKernelEntry::streaming(
                    "default",
                    vec![stream_item("a"), stream_item("b")],
                )]);
                let mut hooks = Hooks::new();
                let (begin, _begin_calls) = MockHook::sink();
                let (output, _output_calls) = MockHook::transform(entity_map! { "seen" => true });
                let (end, _end_calls) = MockHook::sink();
                hooks.insert(Hooks::BEGIN, Box::new(begin));
                hooks.insert(Hooks::OUTPUT, Box::new(output));
                hooks.insert(Hooks::END, Box::new(end));
                drive(locator, kernel, reference("nb", "c1"), Some(hooks))
            },
            expected: Expected {
                stream_items_len: Some(0), // drained by the output hook
                kernel_slug: Some("default".to_string()),
                hook_results_len: Some(2), // transform form returned an entity per item
                hook_calls_contain: vec![
                    "begin:none".to_string(),
                    "output:some".to_string(),
                    "end:none".to_string(),
                ],
                ..Expected::default()
            },
        },
        RunnerCase {
            test_title: Some("callable model returns the in-program result entity".to_string()),
            run: || {
                let mut locator = MockLocator::new();
                locator.add("nb", "add", callable_cell());
                let kernel = MockKernel::new(vec![MockKernelEntry::callable(
                    "rust-baked",
                    entity_map! { "value" => 42i64 },
                )]);
                let mut hooks = Hooks::new();
                let (begin, _) = MockHook::sink();
                let (end, _) = MockHook::sink();
                hooks.insert(Hooks::BEGIN, Box::new(begin));
                hooks.insert(Hooks::END, Box::new(end));
                drive(locator, kernel, reference("nb", "add"), Some(hooks))
            },
            expected: Expected {
                result_value: Some(42),
                kernel_slug: None, // callable returns no KernelExecution
                last_cell_source: Some("".to_string()),
                hook_calls_contain: vec!["begin:none".to_string(), "end:none".to_string()],
                ..Expected::default()
            },
        },
        RunnerCase {
            test_title: Some("callable model with no fn result is UnsupportedSignature, never a fallback".to_string()),
            run: || {
                let mut locator = MockLocator::new();
                locator.add("nb", "add", callable_cell());
                let kernel = MockKernel::new(vec![MockKernelEntry::streaming("default", vec![])]);
                drive(locator, kernel, reference("nb", "add"), None)
            },
            expected: Expected {
                error_contains: Some("kernel: unsupported execution model: callable".to_string()),
                ..Expected::default()
            },
        },
        RunnerCase {
            test_title: Some("a failing hook aborts the script run with KernelError::Hook".to_string()),
            run: || {
                let mut locator = MockLocator::new();
                locator.add("nb", "c1", script_cell(None));
                let kernel = MockKernel::new(vec![MockKernelEntry::streaming(
                    "default",
                    vec![stream_item("a")],
                )]);
                let mut hooks = Hooks::new();
                let (output, _) = MockHook::failing(CallbackError::Rejected("no".to_string()));
                hooks.insert(Hooks::OUTPUT, Box::new(output));
                drive(locator, kernel, reference("nb", "c1"), Some(hooks))
            },
            expected: Expected {
                error_contains: Some("kernel: hook failed: output callback rejected item: no".to_string()),
                ..Expected::default()
            },
        },
        RunnerCase {
            test_title: Some("kernel execute error propagates as RunnerError::Kernel".to_string()),
            run: || {
                let mut locator = MockLocator::new();
                locator.add("nb", "c1", script_cell(None));
                let kernel = MockKernel::new(vec![MockKernelEntry::failing(
                    "default",
                    KernelError::Execute("boom".to_string()),
                )]);
                drive(locator, kernel, reference("nb", "c1"), None)
            },
            expected: Expected {
                error_contains: Some("kernel: kernel execution failed: boom".to_string()),
                ..Expected::default()
            },
        },
        RunnerCase {
            test_title: Some("unknown kernel hint is RunnerError::Kernel(NotFound)".to_string()),
            run: || {
                let mut locator = MockLocator::new();
                locator.add("nb", "c1", script_cell(Some("gpu")));
                let kernel = MockKernel::new(vec![MockKernelEntry::streaming("default", vec![])]);
                drive(locator, kernel, reference("nb", "c1"), None)
            },
            expected: Expected {
                error_contains: Some("kernel: no kernel found".to_string()),
                ..Expected::default()
            },
        },
        RunnerCase {
            test_title: Some("locator error propagates as RunnerError::Locator".to_string()),
            run: || {
                let locator = MockLocator::new();
                let kernel = MockKernel::new(vec![MockKernelEntry::streaming("default", vec![])]);
                drive(locator, kernel, reference("nb", "missing"), None)
            },
            expected: Expected {
                error_contains: Some("locator: reference not found".to_string()),
                ..Expected::default()
            },
        },
    ];

    let mut report = TestReport::new(
        "runner_cases",
        "Application suite for src/application.rs: the Runner dispatcher over testkit fakes",
    );
    for case in &test_data {
        let title = new_test_title!(case.test_title.clone());
        report.begin_case(title.clone());
        let outcome = (case.run)();
        check(&mut report, &outcome, &case.expected);
    }
    report.finish();
}

// keep imports used across case shapes
#[allow(unused)]
fn _kinds(k: ExecutionKind) -> &'static str {
    k.as_str()
}
#[allow(unused)]
fn _stream(s: MockStream) {
    let _ = s;
}
