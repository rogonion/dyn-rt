//! Domain suite for the absorbed in-process execution core (ADR 0004/0009):
//! mirrors src/domain/kernel/ (was the notebook-runtime module's src/domain/).
//! The standardized key registry, the error vocabulary (base enums + adapter
//! extension), and the execution-kind dispatch.

use dyn_rt_jupyter_notebook_runtime::{
    CapabilityNotFound, KernelDispatcherError, LocatorError, NotebookCellExecutorError,
    NotebookRuntimeError, UnsupportedSignature,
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
            "locator error: invalid notebook: bad",
        ),
        (
            LocatorError::NotFound("x".into()).into(),
            "locator error: reference not found: x",
        ),
        (
            LocatorError::UnsupportedReference("s3://".into()).into(),
            "locator error: unsupported reference: s3://",
        ),
        (
            KernelDispatcherError::NotFound("py".into()).into(),
            "dispatcher error: not found: py",
        ),
        (
            KernelDispatcherError::ExecutionFailed("boom".into()).into(),
            "dispatcher error: execution failed: boom",
        ),
        (
            KernelDispatcherError::Adapter(Box::new(UnsupportedSignature("script".into()))).into(),
            "dispatcher error: adapter error: unsupported signature: script",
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
    // standalone standard adapter errors box into the port enums' Adapter
    // variant (the runtime has no separate callback stage)
    assert_eq!(
        CapabilityNotFound("dom.element".into()).to_string(),
        "capability not found: dom.element"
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
    assert_eq!(exec_err.to_string(), "dispatcher error: not found: py");
    let runtime_err: NotebookRuntimeError = exec_err.into();
    assert_eq!(
        runtime_err.to_string(),
        "cell executor error: dispatcher error: not found: py"
    );
    assert!(std::error::Error::source(&runtime_err).is_some());
}

// ---------------------------------------------------------------------------
