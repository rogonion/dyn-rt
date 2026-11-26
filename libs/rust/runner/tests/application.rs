//! Application suite for the runner module (ADR 0004/0009):
//! tests/application.rs mirrors src/application.rs — the `Runner` walker
//! (locate → execute → post each streamed item) over the testkit fakes.

use dyn_rt_reflect::as_sequence;
use dyn_rt_runner::adapters::testkit::{
    MockKernel, MockKernelEntry, MockLocator, MockPost, block_on,
};
use dyn_rt_runner::{
    EntityMap, KernelError, PostError, RunResult, Runner, RunnerError, entity_map,
};
use dyn_rt_test_support::{TestReport, new_test_title};

// ---------------------------------------------------------------------------
// Case table plumbing
// ---------------------------------------------------------------------------

/// What one walker case observes after a run.
struct WalkerOutcome {
    result: Option<RunResult>,
    error: Option<RunnerError>,
    seen: Vec<EntityMap>,
}

/// What a case expects to observe.
#[derive(Default)]
struct Expected {
    artifacts_len: Option<usize>,
    artifacts_output_types: Vec<String>,
    artifact0_i64: Option<(String, i64)>,
    error_contains: Option<String>,
    seen_len: Option<usize>,
    kernel_slug: Option<String>,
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

/// Build the runner from fakes, run `reference`, and collect the outcome
/// (result/error plus items the post handler saw — `Runner` fields are pub,
/// so the case can read them after the run).
fn drive(
    locator: MockLocator,
    kernel: MockKernel,
    post: MockPost,
    reference: EntityMap,
) -> WalkerOutcome {
    let runner = Runner::new(locator, kernel, post);
    let args = entity_map! {};
    let outcome = block_on(runner.run(&reference, &args));
    let (result, error) = match outcome {
        Ok(result) => (Some(result), None),
        Err(error) => (None, Some(error)),
    };
    WalkerOutcome {
        seen: runner.post.seen(),
        result,
        error,
    }
}

fn seq_at(map: &EntityMap, key: &str, index: usize) -> Option<EntityMap> {
    map.get(key)
        .and_then(as_sequence)
        .and_then(|seq| seq.reflect_get(index))
        .and_then(|item| item.reflect_as_any().downcast_ref::<EntityMap>().cloned())
}

fn seq_len(map: &EntityMap, key: &str) -> usize {
    map.get(key)
        .and_then(as_sequence)
        .map(|seq| seq.reflect_length())
        .unwrap_or(0)
}

fn artifact_output_types(result: &RunResult) -> Vec<String> {
    result
        .0
        .get("artifacts")
        .and_then(as_sequence)
        .map(|seq| {
            seq.reflect_iter()
                .filter_map(|item| {
                    item.reflect_as_any()
                        .downcast_ref::<EntityMap>()
                        .and_then(|map| map.get_str("output_type").map(|s| s.to_string()))
                })
                .collect()
        })
        .unwrap_or_default()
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
    let Some(result) = &outcome.result else {
        return;
    };
    if let Some(want) = expected.artifacts_len {
        let got = seq_len(&result.0, "artifacts");
        if got != want {
            report.fail_case(format!("artifacts len: expected {want}, got {got}"));
        }
    }
    if !expected.artifacts_output_types.is_empty() {
        let got = artifact_output_types(result);
        if got != expected.artifacts_output_types {
            report.fail_case(format!(
                "artifact output_types: expected {:?}, got {:?}",
                expected.artifacts_output_types, got
            ));
        }
    }
    if let Some((key, want)) = &expected.artifact0_i64 {
        let got = seq_at(&result.0, "artifacts", 0).and_then(|a| a.get_i64(key));
        if got != Some(*want) {
            report.fail_case(format!(
                "artifact[0].{key}: expected Some({want}), got {got:?}"
            ));
        }
    }
    if let Some(want) = expected.seen_len {
        if outcome.seen.len() != want {
            report.fail_case(format!(
                "post handler seen: expected {want} items, got {}",
                outcome.seen.len()
            ));
        }
    }
    if let Some(want) = &expected.kernel_slug {
        let got = result
            .0
            .get("resolved_kernel")
            .and_then(|k| k.reflect_as_any().downcast_ref::<EntityMap>())
            .and_then(|map| map.get_str("slug").map(|s| s.to_string()));
        if got.as_deref() != Some(want.as_str()) {
            report.fail_case(format!(
                "resolved_kernel slug: expected {want:?}, got {got:?}"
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
                "linear run collects each item's handle result as an artifact".to_string(),
            ),
            run: || {
                let mut locator = MockLocator::new();
                locator.add("nb", "c1", cell_with(None));
                let kernel = MockKernel::new(vec![MockKernelEntry::streaming(
                    "default",
                    vec![stream_item("a"), stream_item("b")],
                )]);
                drive(
                    locator,
                    kernel,
                    MockPost::echo(),
                    reference("nb", "c1"),
                )
            },
            expected: Expected {
                artifacts_len: Some(2),
                artifacts_output_types: vec!["stream".to_string(), "stream".to_string()],
                seen_len: Some(2),
                kernel_slug: Some("default".to_string()),
                ..Expected::default()
            },
        },
        WalkerCase {
            test_title: Some("empty stream yields zero artifacts".to_string()),
            run: || {
                let mut locator = MockLocator::new();
                locator.add("nb", "c1", cell_with(None));
                let kernel = MockKernel::new(vec![MockKernelEntry::streaming("default", vec![])]);
                drive(locator, kernel, MockPost::echo(), reference("nb", "c1"))
            },
            expected: Expected {
                artifacts_len: Some(0),
                seen_len: Some(0),
                kernel_slug: Some("default".to_string()),
                ..Expected::default()
            },
        },
        WalkerCase {
            test_title: Some("scripted fixed results come back in order".to_string()),
            run: || {
                let mut locator = MockLocator::new();
                locator.add("nb", "c1", cell_with(None));
                let kernel = MockKernel::new(vec![MockKernelEntry::streaming(
                    "default",
                    vec![stream_item("a"), stream_item("b")],
                )]);
                let post = MockPost::fixed(vec![
                    entity_map! { "output_type" => "result".to_string(), "n" => 1i64 },
                    entity_map! { "output_type" => "result".to_string(), "n" => 2i64 },
                ]);
                drive(locator, kernel, post, reference("nb", "c1"))
            },
            expected: Expected {
                artifacts_len: Some(2),
                artifacts_output_types: vec!["result".to_string(), "result".to_string()],
                seen_len: Some(2),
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
                    MockPost::echo(),
                    reference("nb", "missing"),
                )
            },
            expected: Expected {
                error_contains: Some("locator: reference not found".to_string()),
                ..Expected::default()
            },
        },
        WalkerCase {
            test_title: Some("unknown kernel hint is RunnerError::Kernel(NotFound)".to_string()),
            run: || {
                let mut locator = MockLocator::new();
                locator.add("nb", "c1", cell_with(Some("gpu")));
                let kernel = MockKernel::new(vec![MockKernelEntry::streaming("default", vec![])]);
                drive(locator, kernel, MockPost::echo(), reference("nb", "c1"))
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
                drive(locator, kernel, MockPost::echo(), reference("nb", "c1"))
            },
            expected: Expected {
                error_contains: Some("kernel: kernel execution failed: boom".to_string()),
                ..Expected::default()
            },
        },
        WalkerCase {
            test_title: Some("post handler error propagates as RunnerError::Post".to_string()),
            run: || {
                let mut locator = MockLocator::new();
                locator.add("nb", "c1", cell_with(None));
                let kernel = MockKernel::new(vec![MockKernelEntry::streaming(
                    "default",
                    vec![stream_item("a")],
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
                "the handler drives a full continuation itself through the Ports (locate → execute → drain)".to_string(),
            ),
            run: || {
                let mut locator = MockLocator::new();
                locator.add("nb", "c1", cell_with(None));
                locator.add("nb", "c2", cell_with(Some("leaf")));
                let kernel = MockKernel::new(vec![
                    MockKernelEntry::streaming("default", vec![stream_item("root")]),
                    MockKernelEntry::streaming("leaf", vec![stream_item("leaf-out")]),
                ]);
                let post = MockPost::probe_ports(reference("nb", "c2"));
                drive(locator, kernel, post, reference("nb", "c1"))
            },
            expected: Expected {
                artifacts_len: Some(1),
                seen_len: Some(1),
                // the artifact records what the handler's own continuation produced:
                // the leaf kernel ran and streamed exactly one item
                artifact0_i64: Some(("continuation_items".to_string(), 1)),
                kernel_slug: Some("default".to_string()),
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
