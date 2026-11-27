//! Domain suite for the notebook-runtime module (ADR 0004/0009): tests/domain.rs mirrors
//! src/domain/. Entities, the standardized key registry, the error vocabulary
//! (base enums + adapter extension), and the execution-kind dispatch.

use dyn_rt_notebook_runtime::{
    CallbackError, CapabilityNotFound, KernelDispatcherError, LocatorError,
    NotebookCellExecutorError, NotebookRuntimeError, UnsupportedSignature, box_reflect, entity_map,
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
// Error vocabulary: base enums + Adapter extension, Display (local contract —
// inline per ADR 0004 tier 3, like shared's error suite)
// ---------------------------------------------------------------------------

#[test]
fn error_display_covers_all_variants() {
    let cases: Vec<(NotebookRuntimeError, &str)> = vec![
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
            KernelDispatcherError::NotFound("py".into()).into(),
            "dispatcher: no kernel found: py",
        ),
        (
            KernelDispatcherError::Execute("boom".into()).into(),
            "dispatcher: kernel execution failed: boom",
        ),
        (
            KernelDispatcherError::Adapter(Box::new(UnsupportedSignature("script".into()))).into(),
            "dispatcher: adapter error: unsupported signature: script",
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
    // CallbackError is a standalone standard error adapters box into
    // KernelDispatcherError::Adapter (the runtime has no callback stage)
    assert_eq!(
        CallbackError::Failed("io".into()).to_string(),
        "callback failed: io"
    );
    assert_eq!(
        CallbackError::Adapter(Box::new(CapabilityNotFound("dom.element".into()))).to_string(),
        "adapter error: capability not found: dom.element"
    );
    // the Adapter variant chains through Error::source() (the typical
    // extension mechanism)
    let err = KernelDispatcherError::Adapter(Box::new(UnsupportedSignature("callable".into())));
    let source = std::error::Error::source(&err).expect("Adapter variant must expose its source");
    assert_eq!(source.to_string(), "unsupported signature: callable");
    let runtime_err: NotebookRuntimeError = err.into();
    assert!(std::error::Error::source(&runtime_err).is_some());
    // the cell-executor port has its OWN error enum, distinct from the
    // runtime-level one: dispatcher failures chain cell executor -> runtime
    let exec_err: NotebookCellExecutorError = KernelDispatcherError::NotFound("py".into()).into();
    assert_eq!(exec_err.to_string(), "dispatcher: no kernel found: py");
    let runtime_err: NotebookRuntimeError = exec_err.into();
    assert_eq!(
        runtime_err.to_string(),
        "cell executor: dispatcher: no kernel found: py"
    );
    assert!(std::error::Error::source(&runtime_err).is_some());
}

// ---------------------------------------------------------------------------
