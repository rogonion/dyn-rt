//! Domain suite for the runner module (ADR 0004/0009): tests/domain.rs mirrors
//! src/domain/. Entities, the standardized key registry, the error vocabulary
//! (base enums + adapter extension), and the execution-kind dispatch.

use dyn_rt_runner::domain::nbformat::{DYNRT_CONTRACT, DYNRT_METADATA};
use dyn_rt_runner::{
    CTX_CELL, CTX_HOOKS, CTX_KERNEL_LAST_CELL, CTX_RUN, CallbackError, CapabilityNotFound,
    EntityMap, ExecutionKind, HOOK_BEGIN, HOOK_END, HOOK_OUTPUT, KernelError, LocatorError,
    RunnerError, UnsupportedSignature, box_reflect, entity_map,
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
                m.insert("a", box_reflect("y".to_string()));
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
        let title = new_test_title!(case.test_title.clone());
        report.begin_case(title.clone());
        let probe = (case.run)();
        if title.as_str().contains("insertion order") {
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
        } else if title.as_str().contains("remove") {
            if probe.len != 0 {
                report.fail_case(format!(
                    "expected removal to succeed, len marker {}",
                    probe.len
                ));
            }
        } else {
            report.fail_case("unknown case".to_string());
        }
    }
    report.finish();
}

// ---------------------------------------------------------------------------
// Key registry: the standardized spelling (consts are the contract)
// ---------------------------------------------------------------------------

#[test]
fn key_registry_cases() {
    let cases: Vec<(&str, &str)> = vec![
        ("dynrt:cell", CTX_CELL),
        ("dynrt:run", CTX_RUN),
        ("dynrt:hooks", CTX_HOOKS),
        (
            "dynrt:kernel.descriptor",
            dyn_rt_runner::CTX_KERNEL_DESCRIPTOR,
        ),
        ("dynrt:kernel.kernels", dyn_rt_runner::CTX_KERNEL_KERNELS),
        ("dynrt:kernel.last_cell", CTX_KERNEL_LAST_CELL),
        ("dynrt:kernel.cells", dyn_rt_runner::CTX_KERNEL_CELLS),
        ("dynrt:kernel.cell", dyn_rt_runner::CTX_KERNEL_CELL),
        ("begin", HOOK_BEGIN),
        ("output", HOOK_OUTPUT),
        ("end", HOOK_END),
    ];
    let mut report = TestReport::new(
        "key_registry_cases",
        "Domain suite for `src/domain/keys.rs`: standardized context/hook key spellings",
    );
    for (i, (want, got)) in cases.iter().enumerate() {
        report.begin_case(new_test_title!(Some(format!("key {i}: {want}"))));
        if want != got {
            report.fail_case(format!("expected {want:?}, got {got:?}"));
        }
    }
    report.finish();
}

// ---------------------------------------------------------------------------
// Error vocabulary: base enums + Adapter extension, Display (local contract —
// inline per ADR 0004 tier 3, like shared's error suite)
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
            KernelError::Execute("boom".into()).into(),
            "kernel: kernel execution failed: boom",
        ),
        (
            KernelError::Adapter(Box::new(UnsupportedSignature("script".into()))).into(),
            "kernel: adapter error: unsupported signature: script",
        ),
        (
            CallbackError::Failed("io".into()).into(),
            "callback: callback failed: io",
        ),
        (
            CallbackError::Adapter(Box::new(CapabilityNotFound("dom.element".into()))).into(),
            "callback: adapter error: capability not found: dom.element",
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
    // the Adapter variant chains through Error::source() (the typical
    // extension mechanism)
    let err = KernelError::Adapter(Box::new(UnsupportedSignature("callable".into())));
    let source = std::error::Error::source(&err).expect("Adapter variant must expose its source");
    assert_eq!(source.to_string(), "unsupported signature: callable");
    let runner_err: RunnerError = err.into();
    assert!(std::error::Error::source(&runner_err).is_some());
}

// ---------------------------------------------------------------------------
// ExecutionKind: dispatch from the cell's metadata.dynrt.contract
// ---------------------------------------------------------------------------

/// A cell with the given `metadata.dynrt` map.
fn cell_with_dynrt(dynrt: EntityMap) -> EntityMap {
    let mut metadata = EntityMap::new();
    metadata.insert(DYNRT_METADATA, box_reflect(dynrt));
    entity_map! {
        "cell_type" => "code".to_string(),
        "metadata" => metadata,
    }
}

#[test]
fn execution_kind_cases() {
    let mut report = TestReport::new(
        "execution_kind_cases",
        "Domain suite for `src/domain/run.rs`: ExecutionKind::of reads metadata.dynrt.contract",
    );

    report.begin_case(new_test_title!(Some(
        "metadata.dynrt.contract = \"fn\" is Callable".to_string()
    )));
    let cell = cell_with_dynrt(entity_map! { DYNRT_CONTRACT => "fn".to_string() });
    if ExecutionKind::of(&cell) != ExecutionKind::Callable {
        report.fail_case(format!(
            "expected Callable, got {:?}",
            ExecutionKind::of(&cell)
        ));
    }

    report.begin_case(new_test_title!(Some(
        "contract = \"script\" (or absent) is Script".to_string()
    )));
    let script = cell_with_dynrt(entity_map! { DYNRT_CONTRACT => "script".to_string() });
    let bare = entity_map! { "cell_type" => "code".to_string() };
    if ExecutionKind::of(&script) != ExecutionKind::Script
        || ExecutionKind::of(&bare) != ExecutionKind::Script
    {
        report.fail_case("expected Script for script/absent contract".to_string());
    }

    report.begin_case(new_test_title!(Some(
        "variant names are the adapter vocabulary for unsupported_signature".to_string()
    )));
    if ExecutionKind::Script.as_str() != "script" || ExecutionKind::Callable.as_str() != "callable"
    {
        report.fail_case("ExecutionKind::as_str must be script/callable".to_string());
    }
    report.finish();
}
