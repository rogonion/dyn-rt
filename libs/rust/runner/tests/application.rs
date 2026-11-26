//! Application suite for the runner module (ADR 0004/0009):
//! tests/application.rs mirrors src/application.rs — the `Runner` walker
//! (locate → execute → post each streamed item) over the testkit fakes.
//! The walker tracks nothing, so cases assert only the outcome (Ok/Err) and
//! what the ADAPTERS recorded themselves (items seen, notes, last cell).

use dyn_rt_runner::adapters::block_on::block_on;
use dyn_rt_runner::adapters::runners::testkit::{
    MockKernel, MockKernelEntry, MockLocator, MockPost,
};
use dyn_rt_runner::{EntityMap, Kernel, KernelError, PostError, Runner, RunnerError, entity_map};
use dyn_rt_test_support::{TestReport, new_test_title};

// ---------------------------------------------------------------------------
// Case table plumbing
// ---------------------------------------------------------------------------

/// What one walker case observes after a run.
struct WalkerOutcome {
    error: Option<RunnerError>,
    seen: Vec<EntityMap>,
    notes: Vec<String>,
    last_cell_source: Option<String>,
}

/// What a case expects to observe.
#[derive(Default)]
struct Expected {
    error_contains: Option<String>,
    seen_len: Option<usize>,
    notes_contain: Vec<String>,
    last_cell_source: Option<String>,
}

struct WalkerCase {
    test_title: Option<String>,
    run: fn() -> WalkerOutcome,
    expected: Expected,
}

fn reference(notebook: &str, cell: &str) -> EntityMap {
    entity_map! {
        "notebook" => notebook.to_string(),
        "cell" => cell.to_string(),
    }
}

fn cell_with(kernel_hint: Option<&str>) -> EntityMap {
    let mut cell = entity_map! {
        "cell_type" => "code".to_string(),
        "source" => "print(1)".to_string(),
    };
    if let Some(slug) = kernel_hint {
        cell.insert("kernel", dyn_rt_runner::box_reflect(slug.to_string()));
    }
    cell
}

fn stream_item(name: &str) -> EntityMap {
    entity_map! {
        "output_type" => "stream".to_string(),
        "name" => name.to_string(),
        "text" => format!("out-{name}"),
    }
}

/// Build the runner from fakes, run `reference`, and collect what the
/// adapters recorded themselves (`Runner` fields are pub).
fn drive(
    locator: MockLocator,
    kernel: MockKernel,
    post: MockPost,
    reference: EntityMap,
) -> WalkerOutcome {
    let runner = Runner::new(locator, kernel, post);
    let args = entity_map! {};
    let error = block_on(runner.run(&reference, &args)).err();
    WalkerOutcome {
        error,
        seen: runner.post.seen(),
        notes: runner.post.notes(),
        last_cell_source: runner
            .kernel
            .last_cell()
            .and_then(|cell| cell.get_str("source").map(|s| s.to_string())),
    }
}

fn check(report: &mut TestReport, outcome: &WalkerOutcome, expected: &Expected) {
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
    if let Some(want) = expected.seen_len {
        if outcome.seen.len() != want {
            report.fail_case(format!(
                "post handler seen: expected {want} items, got {}",
                outcome.seen.len()
            ));
        }
    }
    for want in &expected.notes_contain {
        if !outcome
            .notes
            .iter()
            .any(|note| note.contains(want.as_str()))
        {
            report.fail_case(format!(
                "handler notes: expected one containing {want:?}, got {:?}",
                outcome.notes
            ));
        }
    }
    if let Some(want) = &expected.last_cell_source {
        if outcome.last_cell_source.as_deref() != Some(want.as_str()) {
            report.fail_case(format!(
                "kernel last_cell source: expected {want:?}, got {:?}",
                outcome.last_cell_source
            ));
        }
    }
}

// ---------------------------------------------------------------------------
// The walker case table
// ---------------------------------------------------------------------------

#[test]
fn walker_cases() {
    let test_data: Vec<WalkerCase> = vec![
        WalkerCase {
            test_title: Some(
                "linear run hands every streamed item to the post handler".to_string(),
            ),
            run: || {
                let mut locator = MockLocator::new();
                locator.add("nb", "c1", cell_with(None));
                let kernel = MockKernel::new(vec![MockKernelEntry::streaming(
                    "default",
                    vec![stream_item("a"), stream_item("b")],
                )]);
                drive(locator, kernel, MockPost::record(), reference("nb", "c1"))
            },
            expected: Expected {
                seen_len: Some(2),
                last_cell_source: Some("print(1)".to_string()),
                ..Expected::default()
            },
        },
        WalkerCase {
            test_title: Some("empty stream is a clean Ok with nothing seen".to_string()),
            run: || {
                let mut locator = MockLocator::new();
                locator.add("nb", "c1", cell_with(None));
                let kernel = MockKernel::new(vec![MockKernelEntry::streaming("default", vec![])]);
                drive(locator, kernel, MockPost::record(), reference("nb", "c1"))
            },
            expected: Expected {
                seen_len: Some(0),
                last_cell_source: Some("print(1)".to_string()),
                ..Expected::default()
            },
        },
        WalkerCase {
            test_title: Some("locator error propagates as RunnerError::Locator".to_string()),
            run: || {
                let locator = MockLocator::new();
                let kernel = MockKernel::new(vec![MockKernelEntry::streaming("default", vec![])]);
                drive(
                    locator,
                    kernel,
                    MockPost::record(),
                    reference("nb", "missing"),
                )
            },
            expected: Expected {
                error_contains: Some("locator: reference not found".to_string()),
                seen_len: Some(0),
                ..Expected::default()
            },
        },
        WalkerCase {
            test_title: Some("unknown kernel hint is RunnerError::Kernel(NotFound)".to_string()),
            run: || {
                let mut locator = MockLocator::new();
                locator.add("nb", "c1", cell_with(Some("gpu")));
                let kernel = MockKernel::new(vec![MockKernelEntry::streaming("default", vec![])]);
                drive(locator, kernel, MockPost::record(), reference("nb", "c1"))
            },
            expected: Expected {
                error_contains: Some("kernel: no kernel found".to_string()),
                ..Expected::default()
            },
        },
        WalkerCase {
            test_title: Some("kernel execute error propagates as RunnerError::Kernel".to_string()),
            run: || {
                let mut locator = MockLocator::new();
                locator.add("nb", "c1", cell_with(None));
                let kernel = MockKernel::new(vec![MockKernelEntry::failing(
                    "default",
                    KernelError::Execute("boom".to_string()),
                )]);
                drive(locator, kernel, MockPost::record(), reference("nb", "c1"))
            },
            expected: Expected {
                error_contains: Some("kernel: kernel execution failed: boom".to_string()),
                seen_len: Some(0),
                ..Expected::default()
            },
        },
        WalkerCase {
            test_title: Some(
                "post handler error propagates as RunnerError::Post and stops the run".to_string(),
            ),
            run: || {
                let mut locator = MockLocator::new();
                locator.add("nb", "c1", cell_with(None));
                let kernel = MockKernel::new(vec![MockKernelEntry::streaming(
                    "default",
                    vec![stream_item("a"), stream_item("b")],
                )]);
                let post = MockPost::fail(PostError::Rejected("no".to_string()));
                drive(locator, kernel, post, reference("nb", "c1"))
            },
            expected: Expected {
                error_contains: Some("post: post handler rejected item: no".to_string()),
                seen_len: Some(1),
                ..Expected::default()
            },
        },
        WalkerCase {
            test_title: Some(
                "the handler wires its own locator+kernel and drives a continuation per item"
                    .to_string(),
            ),
            run: || {
                // the runner's ports
                let mut locator = MockLocator::new();
                locator.add("nb", "c1", cell_with(None));
                let kernel = MockKernel::new(vec![MockKernelEntry::streaming(
                    "default",
                    vec![stream_item("root")],
                )]);
                // the handler's OWN wired-in ports for continuation
                let mut own_locator = MockLocator::new();
                own_locator.add("nb", "c2", cell_with(Some("leaf")));
                let own_kernel = MockKernel::new(vec![MockKernelEntry::streaming(
                    "leaf",
                    vec![stream_item("leaf-out")],
                )]);
                let post = MockPost::continuation(reference("nb", "c2"), own_locator, own_kernel);
                drive(locator, kernel, post, reference("nb", "c1"))
            },
            expected: Expected {
                seen_len: Some(1),
                notes_contain: vec!["continuation kernel=leaf items=1".to_string()],
                ..Expected::default()
            },
        },
    ];

    let mut report = TestReport::new(
        "walker_cases",
        "Application suite for src/application.rs: the Runner walker over testkit fakes",
    );
    for case in &test_data {
        let title = new_test_title!(case.test_title.clone());
        report.begin_case(title.clone());
        let outcome = (case.run)();
        check(&mut report, &outcome, &case.expected);
    }
    report.finish();
}
