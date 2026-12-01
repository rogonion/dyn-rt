//! Errors of the kernel face (server↔kernel seam): the [`KernelBackend`] and
//! [`KernelProvisioner`] ports, plus the absorbed in-process execution core.

use crate::domain::error::port_error;

port_error!(KernelBackendError, "Errors from the KernelBackend port (kernel face).", {
    NotFound(String) => "backend not found",
    UnsupportedMessage(String) => "unsupported message type",
    ExecutionFailed(String) => "execution failed",
    ShutdownFailed(String) => "shutdown failed",
});

port_error!(ProvisionerError, "Errors from the KernelProvisioner port (kernel face).", {
    UnknownKernel(String) => "unknown kernel name",
    LaunchFailed(String) => "kernel launch failed",
});

port_error!(LocatorError, "Errors from the Locator port (absorbed execution core).", {
    InvalidNotebook(String) => "invalid notebook",
    NotFound(String) => "reference not found",
    UnsupportedReference(String) => "unsupported reference",
});

port_error!(KernelDispatcherError, "Errors from the KernelDispatcher port (absorbed execution core).", {
    NotFound(String) => "not found",
    UnsupportedSignature(String) => "unsupported signature",
    ExecutionFailed(String) => "execution failed",
});

/// Errors from the NotebookCellExecutor port (absorbed execution core): wraps
/// the dispatcher error of the blanket `prepare`+`execute` composition.
#[non_exhaustive]
#[derive(Debug)]
pub enum NotebookCellExecutorError {
    Dispatcher(KernelDispatcherError),
    /// Adapter-defined failure, boxed; downcast via `Error::source()`.
    Adapter(Box<dyn std::error::Error>),
}

impl std::fmt::Display for NotebookCellExecutorError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            NotebookCellExecutorError::Dispatcher(inner) => write!(f, "dispatcher error: {inner}"),
            NotebookCellExecutorError::Adapter(inner) => write!(f, "adapter error: {inner}"),
        }
    }
}

impl std::error::Error for NotebookCellExecutorError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            NotebookCellExecutorError::Dispatcher(inner) => Some(inner),
            NotebookCellExecutorError::Adapter(inner) => Some(inner.as_ref()),
        }
    }
}

impl From<KernelDispatcherError> for NotebookCellExecutorError {
    fn from(e: KernelDispatcherError) -> Self {
        NotebookCellExecutorError::Dispatcher(e)
    }
}

/// The NotebookRuntime-level error (absorbed execution core): which stage of
/// the one-cell pipeline (locate / dispatch / execute) failed.
#[non_exhaustive]
#[derive(Debug)]
pub enum NotebookRuntimeError {
    Locator(LocatorError),
    Dispatcher(KernelDispatcherError),
    CellExecutor(NotebookCellExecutorError),
    /// Adapter-defined failure, boxed; downcast via `Error::source()`.
    Adapter(Box<dyn std::error::Error>),
}

impl std::fmt::Display for NotebookRuntimeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            NotebookRuntimeError::Locator(inner) => write!(f, "locator error: {inner}"),
            NotebookRuntimeError::Dispatcher(inner) => write!(f, "dispatcher error: {inner}"),
            NotebookRuntimeError::CellExecutor(inner) => write!(f, "cell executor error: {inner}"),
            NotebookRuntimeError::Adapter(inner) => write!(f, "adapter error: {inner}"),
        }
    }
}

impl std::error::Error for NotebookRuntimeError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            NotebookRuntimeError::Locator(inner) => Some(inner),
            NotebookRuntimeError::Dispatcher(inner) => Some(inner),
            NotebookRuntimeError::CellExecutor(inner) => Some(inner),
            NotebookRuntimeError::Adapter(inner) => Some(inner.as_ref()),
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

/// Standard adapter error: the dispatcher does not serve this execution kind.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnsupportedSignature(pub String);

impl std::fmt::Display for UnsupportedSignature {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "unsupported signature: {}", self.0)
    }
}

impl std::error::Error for UnsupportedSignature {}

/// Standard adapter error: a context capability lookup missed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CapabilityNotFound(pub String);

impl std::fmt::Display for CapabilityNotFound {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "capability not found: {}", self.0)
    }
}

impl std::error::Error for CapabilityNotFound {}
