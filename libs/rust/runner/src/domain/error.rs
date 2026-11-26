//! Closed error vocabulary for the runner module (ADR 0002/0011): each port
//! owns its enum, `RunnerError` wraps them all plus `Guard`. Adapters
//! translate native failures into these variants; nothing else crosses the
//! boundary.

use std::fmt;

/// Errors from the [`Locator`](super::ports::Locator) port.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LocatorError {
    /// The referenced notebook file is not a schema-valid nbformat v4 document.
    InvalidNotebook(String),
    /// The reference does not resolve to a notebook/cell.
    NotFound(String),
    /// The reference scheme is not supported by this locator.
    UnsupportedReference(String),
}

impl fmt::Display for LocatorError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LocatorError::InvalidNotebook(msg) => write!(f, "invalid notebook: {msg}"),
            LocatorError::NotFound(msg) => write!(f, "reference not found: {msg}"),
            LocatorError::UnsupportedReference(msg) => write!(f, "unsupported reference: {msg}"),
        }
    }
}

impl std::error::Error for LocatorError {}

/// Errors from the [`Kernel`](super::ports::Kernel) port (which is its own
/// registry: each model method resolves the concrete kernel for a cell
/// first).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KernelError {
    /// No kernel registered / matched the cell.
    NotFound(String),
    /// A `require`-class kernel hint could not be satisfied.
    UnsatisfiedRequirement(String),
    /// The kernel does not serve this execution model — never a silent
    /// fallback to another model.
    UnsupportedSignature(String),
    /// A hook the kernel drove (begin/output/end) failed.
    Hook(CallbackError),
    /// The kernel failed to execute the cell.
    Execute(String),
}

impl fmt::Display for KernelError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            KernelError::NotFound(msg) => write!(f, "no kernel found: {msg}"),
            KernelError::UnsatisfiedRequirement(msg) => {
                write!(f, "unsatisfied kernel requirement: {msg}")
            }
            KernelError::UnsupportedSignature(model) => {
                write!(f, "unsupported execution model: {model}")
            }
            KernelError::Hook(err) => write!(f, "hook failed: {err}"),
            KernelError::Execute(msg) => write!(f, "kernel execution failed: {msg}"),
        }
    }
}

impl std::error::Error for KernelError {}

/// Errors from the [`OutputCallback`](super::ports::OutputCallback) — the
/// collapsed post-handler passed explicitly to an execution model call.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CallbackError {
    /// The callback rejected the item.
    Rejected(String),
    /// The callback failed internally.
    Failed(String),
}

impl fmt::Display for CallbackError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CallbackError::Rejected(msg) => write!(f, "output callback rejected item: {msg}"),
            CallbackError::Failed(msg) => write!(f, "output callback failed: {msg}"),
        }
    }
}

impl std::error::Error for CallbackError {}

/// The runner-level error: wraps every port/callback error.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RunnerError {
    Locator(LocatorError),
    Kernel(KernelError),
    Callback(CallbackError),
}

impl fmt::Display for RunnerError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            RunnerError::Locator(e) => write!(f, "locator: {e}"),
            RunnerError::Kernel(e) => write!(f, "kernel: {e}"),
            RunnerError::Callback(e) => write!(f, "callback: {e}"),
        }
    }
}

impl std::error::Error for RunnerError {}

impl From<LocatorError> for RunnerError {
    fn from(e: LocatorError) -> Self {
        RunnerError::Locator(e)
    }
}

impl From<KernelError> for RunnerError {
    fn from(e: KernelError) -> Self {
        RunnerError::Kernel(e)
    }
}

impl From<CallbackError> for RunnerError {
    fn from(e: CallbackError) -> Self {
        RunnerError::Callback(e)
    }
}
