//! Error vocabulary for the runner module (ADR 0002/0011). Each port owns a
//! BASE error enum marked `#[non_exhaustive]`: the mechanical variants cover
//! only the one-cell pipeline (locate / execute / hook), and adapters extend
//! them through the `Adapter(Box<dyn Error>)` variant — the typical Rust
//! extension mechanism (a transparent source variant; `Error::source()`
//! chains to it). `RunnerError` wraps the per-stage errors. The standard
//! adapter-level errors (`UnsupportedSignature`, `CapabilityNotFound`) live
//! here for adapters to reuse; adapters may equally box their own error enums.

use std::fmt;

/// Standard error code for [`UnsupportedSignature`].
pub const ERR_UNSUPPORTED_SIGNATURE: &str = "unsupported_signature";
/// Standard error code for [`CapabilityNotFound`].
pub const ERR_CAPABILITY_NOT_FOUND: &str = "capability_not_found";

/// Standard adapter error: the kernel does not serve this execution kind —
/// never a silent fallback to another kind. Boxed into
/// [`KernelError::Adapter`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnsupportedSignature(pub String);

impl fmt::Display for UnsupportedSignature {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "unsupported signature: {}", self.0)
    }
}

impl std::error::Error for UnsupportedSignature {}

/// Standard adapter error: a context capability lookup missed (capability
/// must exist — a miss is explicit). Boxed into [`KernelError::Adapter`].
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

/// Errors from the [`Kernel`](super::ports::Kernel) port (which is its own
/// registry: `execute` resolves the concrete kernel for a cell internally).
/// Also the error of [`Context`](super::ports::Context) lookups — the
/// context is kernel-provided.
#[non_exhaustive]
#[derive(Debug)]
pub enum KernelError {
    /// No kernel registered / matched the cell.
    NotFound(String),
    /// The kernel failed to execute the cell.
    Execute(String),
    /// Adapter-defined failure (unsupported signature, capability not found,
    /// budget exceeded, DAG rule, …), boxed; downcast via `Error::source()`.
    Adapter(Box<dyn std::error::Error>),
}

impl fmt::Display for KernelError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            KernelError::NotFound(msg) => write!(f, "no kernel found: {msg}"),
            KernelError::Execute(msg) => write!(f, "kernel execution failed: {msg}"),
            KernelError::Adapter(err) => write!(f, "adapter error: {err}"),
        }
    }
}

impl std::error::Error for KernelError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            KernelError::Adapter(err) => Some(err.as_ref()),
            _ => None,
        }
    }
}

/// Errors from hook cells executed by the runner around the kernel call.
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

/// The runner-level error: which stage of the one-cell pipeline failed.
#[non_exhaustive]
#[derive(Debug)]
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

impl std::error::Error for RunnerError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            RunnerError::Locator(e) => Some(e),
            RunnerError::Kernel(e) => Some(e),
            RunnerError::Callback(e) => Some(e),
        }
    }
}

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
