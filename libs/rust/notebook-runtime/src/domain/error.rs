//! Error vocabulary for the notebook-runtime module (ADR 0002/0011). Each port owns a
//! BASE error enum marked `#[non_exhaustive]`: the mechanical variants cover
//! only the one-cell pipeline (locate / execute / hook), and adapters extend
//! them through the `Adapter(Box<dyn Error>)` variant — the typical Rust
//! extension mechanism (a transparent source variant; `Error::source()`
//! chains to it). `NotebookRuntimeError` wraps the per-stage errors. The standard
//! adapter-level errors (`UnsupportedSignature`, `CapabilityNotFound`) live
//! here for adapters to reuse; adapters may equally box their own error enums.

use std::fmt;

/// Standard error code for [`UnsupportedSignature`].
pub const ERR_UNSUPPORTED_SIGNATURE: &str = "unsupported_signature";
/// Standard error code for [`CapabilityNotFound`].
pub const ERR_CAPABILITY_NOT_FOUND: &str = "capability_not_found";

/// Standard adapter error: the dispatcher does not serve this execution kind —
/// never a silent fallback to another kind. Boxed into
/// [`KernelDispatcherError::Adapter`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnsupportedSignature(pub String);

impl fmt::Display for UnsupportedSignature {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "unsupported signature: {}", self.0)
    }
}

impl std::error::Error for UnsupportedSignature {}

/// Standard adapter error: a context capability lookup missed (capability
/// must exist — a miss is explicit). Boxed into [`KernelDispatcherError::Adapter`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CapabilityNotFound(pub String);

impl fmt::Display for CapabilityNotFound {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "capability not found: {}", self.0)
    }
}

impl std::error::Error for CapabilityNotFound {}

/// Errors from the [`Locator`](super::ports::Locator) port.
#[non_exhaustive]
#[derive(Debug)]
pub enum LocatorError {
    /// The referenced notebook file is not a schema-valid nbformat v4 document.
    InvalidNotebook(String),
    /// The reference does not resolve to a notebook/cell.
    NotFound(String),
    /// The reference scheme is not supported by this locator.
    UnsupportedReference(String),
    /// Adapter-defined failure, boxed; downcast via `Error::source()`.
    Adapter(Box<dyn std::error::Error>),
}

impl fmt::Display for LocatorError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LocatorError::InvalidNotebook(msg) => write!(f, "invalid notebook: {msg}"),
            LocatorError::NotFound(msg) => write!(f, "reference not found: {msg}"),
            LocatorError::UnsupportedReference(msg) => write!(f, "unsupported reference: {msg}"),
            LocatorError::Adapter(err) => write!(f, "adapter error: {err}"),
        }
    }
}

impl std::error::Error for LocatorError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            LocatorError::Adapter(err) => Some(err.as_ref()),
            _ => None,
        }
    }
}

/// Errors from the [`KernelDispatcher`](super::ports::KernelDispatcher) port
/// (which is its own registry: `prepare` resolves the concrete kernel for a
/// cell). Also the error of [`Context`](super::ports::Context) lookups — the
/// context is dispatcher-provided.
#[non_exhaustive]
#[derive(Debug)]
pub enum KernelDispatcherError {
    /// No kernel registered / matched the cell.
    NotFound(String),
    /// The dispatcher failed to execute the cell.
    Execute(String),
    /// Adapter-defined failure (unsupported signature, capability not found,
    /// budget exceeded, DAG rule, …), boxed; downcast via `Error::source()`.
    Adapter(Box<dyn std::error::Error>),
}

impl fmt::Display for KernelDispatcherError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            KernelDispatcherError::NotFound(msg) => write!(f, "no kernel found: {msg}"),
            KernelDispatcherError::Execute(msg) => write!(f, "kernel execution failed: {msg}"),
            KernelDispatcherError::Adapter(err) => write!(f, "adapter error: {err}"),
        }
    }
}

impl std::error::Error for KernelDispatcherError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            KernelDispatcherError::Adapter(err) => Some(err.as_ref()),
            _ => None,
        }
    }
}

/// Errors from hook cells executed by adapters around the dispatcher's `execute` call.
#[non_exhaustive]
#[derive(Debug)]
pub enum CallbackError {
    /// The hook call failed internally.
    Failed(String),
    /// Adapter/hook-defined failure, boxed; downcast via `Error::source()`.
    Adapter(Box<dyn std::error::Error>),
}

impl fmt::Display for CallbackError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CallbackError::Failed(msg) => write!(f, "callback failed: {msg}"),
            CallbackError::Adapter(err) => write!(f, "adapter error: {err}"),
        }
    }
}

impl std::error::Error for CallbackError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            CallbackError::Adapter(err) => Some(err.as_ref()),
            _ => None,
        }
    }
}

/// Errors from the [`NotebookCellExecutor`](super::ports::NotebookCellExecutor)
/// port: executing ONE cell. The mechanical variant is the dispatcher stage
/// the executor delegates to; custom executors box their own failures into
/// `Adapter`.
#[non_exhaustive]
#[derive(Debug)]
pub enum NotebookCellExecutorError {
    /// The underlying dispatcher stage failed (prepare/execute).
    Dispatcher(KernelDispatcherError),
    /// Adapter/custom-executor-defined failure, boxed; downcast via `Error::source()`.
    Adapter(Box<dyn std::error::Error>),
}

impl fmt::Display for NotebookCellExecutorError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            NotebookCellExecutorError::Dispatcher(e) => write!(f, "dispatcher: {e}"),
            NotebookCellExecutorError::Adapter(err) => write!(f, "adapter error: {err}"),
        }
    }
}

impl std::error::Error for NotebookCellExecutorError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            NotebookCellExecutorError::Dispatcher(e) => Some(e),
            NotebookCellExecutorError::Adapter(err) => Some(err.as_ref()),
        }
    }
}

impl From<KernelDispatcherError> for NotebookCellExecutorError {
    fn from(e: KernelDispatcherError) -> Self {
        NotebookCellExecutorError::Dispatcher(e)
    }
}

/// The NotebookRuntime-level error: which stage of the one-cell pipeline failed. (The
/// NotebookRuntime has no hook stage — hooks are adapter-driven — so adapters box
/// [`CallbackError`] into [`KernelDispatcherError::Adapter`] instead.)
#[non_exhaustive]
#[derive(Debug)]
pub enum NotebookRuntimeError {
    Locator(LocatorError),
    Dispatcher(KernelDispatcherError),
    CellExecutor(NotebookCellExecutorError),
}

impl fmt::Display for NotebookRuntimeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            NotebookRuntimeError::Locator(e) => write!(f, "locator: {e}"),
            NotebookRuntimeError::Dispatcher(e) => write!(f, "dispatcher: {e}"),
            NotebookRuntimeError::CellExecutor(e) => write!(f, "cell executor: {e}"),
        }
    }
}

impl std::error::Error for NotebookRuntimeError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            NotebookRuntimeError::Locator(e) => Some(e),
            NotebookRuntimeError::Dispatcher(e) => Some(e),
            NotebookRuntimeError::CellExecutor(e) => Some(e),
        }
    }
}

impl From<LocatorError> for NotebookRuntimeError {
    fn from(e: LocatorError) -> Self {
        NotebookRuntimeError::Locator(e)
    }
}

impl From<KernelDispatcherError> for NotebookRuntimeError {
    fn from(e: KernelDispatcherError) -> Self {
        NotebookRuntimeError::Dispatcher(e)
    }
}

impl From<NotebookCellExecutorError> for NotebookRuntimeError {
    fn from(e: NotebookCellExecutorError) -> Self {
        NotebookRuntimeError::CellExecutor(e)
    }
}
