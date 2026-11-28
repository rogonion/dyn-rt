//! Domain suite for the notebook-runtime module (ADR 0004/0009): tests/domain.rs mirrors
//! src/domain/. The standardized key registry, the error vocabulary
//! (base enums + adapter extension), and the execution-kind dispatch.

use dyn_rt_notebook_runtime::{
    CallbackError, CapabilityNotFound, KernelDispatcherError, LocatorError,
    NotebookCellExecutorError, NotebookRuntimeError, UnsupportedSignature,
};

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
