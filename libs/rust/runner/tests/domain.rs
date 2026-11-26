//! Domain suite for the runner module (ADR 0004/0009): tests/domain.rs mirrors
//! src/domain/. Entities and the error vocabulary.

use dyn_rt_runner::{
    CallbackError, ExecutionKind, KernelError, LocatorError, RunnerError, entity_map,
};
use dyn_rt_test_support::{TestReport, new_test_title};

// ---------------------------------------------------------------------------
// EntityMap: insertion order, duplicate-key replace, accessors
// ---------------------------------------------------------------------------

/// What one entity probe observes.
struct EntityProbe {
    keys: Vec<String>,
    a_str: Option<String>,
    b_num: Option<i64>,
    len: usize,
}

struct EntityCase {
    test_title: Option<String>,
    run: fn() -> EntityProbe,
}

macro_rules! entity_case {
    ($run:expr $(, test_title = $title:expr)?) => {
        EntityCase {
            test_title: None $(.or(Some($title.to_string())))?,
            run: $run,
        }
    };
}

#[test]
fn entity_map_cases() {
    let test_data: Vec<_> = vec![
        entity_case!(
            || {
                let mut m = entity_map! {
                    "b" => 2i64,
                    "a" => "x".to_string(),
                    "c" => true,
                };
                // duplicate key replaces in place, order preserved
                m.insert("a", dyn_rt_runner::box_reflect("y".to_string()));
                EntityProbe {
                    keys: m.iter().map(|(k, _)| k.to_string()).collect(),
                    a_str: m.get_str("a").map(|s| s.to_string()),
                    b_num: m.get_i64("b"),
                    len: m.len(),
                }
            },
            test_title = "insertion order kept, duplicate key replaces in place"
        ),
        entity_case!(
            || {
                let mut m = entity_map! { "n" => 7i64 };
                let removed = m.remove("n").is_some();
                let after = m.get("n").is_some();
                EntityProbe {
                    keys: vec![],
                    a_str: None,
                    b_num: None,
                    len: if removed && !after { 0 } else { 99 },
                }
            },
            test_title = "remove takes the value out"
        ),
    ];

    let mut report = TestReport::new(
        "entity_map_cases",
        "Domain suite for `src/domain/entity.rs`: EntityMap ordering, replace, accessors",
    );
    for case in &test_data {
        let title = new_test_title!(case.test_title);
        report.begin_case(title.clone());
        let probe = (case.run)();
        match title.as_str() {
            t if t.contains("insertion order") => {
                if probe.keys != vec!["b", "a", "c"] {
                    report.fail_case(format!("keys: expected [b, a, c], got {:?}", probe.keys));
                }
                if probe.a_str.as_deref() != Some("y") {
                    report.fail_case(format!(
                        "get_str(a): expected Some(y), got {:?}",
                        probe.a_str
                    ));
                }
                if probe.b_num != Some(2) {
                    report.fail_case(format!(
                        "get_i64(b): expected Some(2), got {:?}",
                        probe.b_num
                    ));
                }
                if probe.len != 3 {
                    report.fail_case(format!("len: expected 3, got {}", probe.len));
                }
            }
            t if t.contains("remove") => {
                if probe.len != 0 {
                    report.fail_case(format!(
                        "expected removal to succeed, len marker {}",
                        probe.len
                    ));
                }
            }
            _ => report.fail_case("unknown case".to_string()),
        }
    }
    report.finish();
}

// ---------------------------------------------------------------------------
// Error vocabulary: closed enums, Display strings (local contract — inline
// per ADR 0004 tier 3, like shared's error suite)
// ---------------------------------------------------------------------------

#[test]
fn error_display_covers_all_variants() {
    let cases: Vec<(RunnerError, &str)> = vec![
        (
            LocatorError::InvalidNotebook("bad".into()).into(),
            "locator: invalid notebook: bad",
        ),
        (
            LocatorError::NotFound("x".into()).into(),
            "locator: reference not found: x",
        ),
        (
            LocatorError::UnsupportedReference("s3://".into()).into(),
            "locator: unsupported reference: s3://",
        ),
        (
            KernelError::NotFound("py".into()).into(),
            "kernel: no kernel found: py",
        ),
        (
            KernelError::UnsatisfiedRequirement("gpu".into()).into(),
            "kernel: unsatisfied kernel requirement: gpu",
        ),
        (
            KernelError::UnsupportedSignature("callable".into()).into(),
            "kernel: unsupported execution model: callable",
        ),
        (
            KernelError::Hook(CallbackError::Rejected("no".into())).into(),
            "kernel: hook failed: output callback rejected item: no",
        ),
        (
            KernelError::Execute("boom".into()).into(),
            "kernel: kernel execution failed: boom",
        ),
        (
            CallbackError::Rejected("no".into()).into(),
            "callback: output callback rejected item: no",
        ),
        (
            CallbackError::Failed("io".into()).into(),
            "callback: output callback failed: io",
        ),
    ];
    for (err, expected) in cases {
        assert_eq!(err.to_string(), expected);
    }
    // the port enums' own Display stays unprefixed
    assert_eq!(
        LocatorError::NotFound("x".into()).to_string(),
        "reference not found: x"
    );
}

// ---------------------------------------------------------------------------
// ExecutionKind: dispatch from the resolved cell's entry.contract
// ---------------------------------------------------------------------------

#[test]
fn execution_kind_cases() {
    let mut report = TestReport::new(
        "execution_kind_cases",
        "Domain suite for `src/domain/run.rs`: ExecutionKind::of reads entry.contract",
    );

    report.begin_case(new_test_title!(Some(
        "entry.contract = \"fn\" dispatches to the callable model".to_string()
    )));
    let cell = entity_map! { "entry" => entity_map! { "contract" => "fn".to_string() } };
    if ExecutionKind::of(&cell) != ExecutionKind::Callable {
        report.fail_case(format!(
            "expected Callable, got {:?}",
            ExecutionKind::of(&cell)
        ));
    }

    report.begin_case(new_test_title!(Some(
        "entry.contract = \"script\" (or absent) dispatches to the script model".to_string()
    )));
    let script = entity_map! { "entry" => entity_map! { "contract" => "script".to_string() } };
    let bare = entity_map! { "cell_type" => "code".to_string() };
    if ExecutionKind::of(&script) != ExecutionKind::Script
        || ExecutionKind::of(&bare) != ExecutionKind::Script
    {
        report.fail_case("expected Script for script/absent contract".to_string());
    }

    report.begin_case(new_test_title!(Some(
        "variant names match the kernel model method names".to_string()
    )));
    if ExecutionKind::Script.as_str() != "script" || ExecutionKind::Callable.as_str() != "callable"
    {
        report.fail_case("ExecutionKind::as_str must equal the model method names".to_string());
    }
    report.finish();
}
