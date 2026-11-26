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

/// Errors from the [`KernelFinder`](super::ports::KernelFinder) and
/// [`Kernel`](super::ports::Kernel) ports.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KernelError {
    /// No kernel registered / matched the cell.
    NotFound(String),
    /// A `require`-class kernel hint could not be satisfied.
    UnsatisfiedRequirement(String),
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
            KernelError::Execute(msg) => write!(f, "kernel execution failed: {msg}"),
        }
    }
}

impl std::error::Error for KernelError {}

/// Errors from the [`PostHandler`](super::ports::PostHandler) port.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PostError {
    /// The handler rejected the item.
    Rejected(String),
    /// The handler failed internally.
    Failed(String),
}

impl fmt::Display for PostError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            PostError::Rejected(msg) => write!(f, "post handler rejected item: {msg}"),
            PostError::Failed(msg) => write!(f, "post handler failed: {msg}"),
        }
    }
}

impl std::error::Error for PostError {}

/// The runner-level error: wraps every port error plus guard trips.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RunnerError {
    Locator(LocatorError),
    Kernel(KernelError),
    Post(PostError),
    /// A guard tripped (e.g. depth budget) — recorded, never a panic.
    Guard(String),
}

impl fmt::Display for RunnerError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            RunnerError::Locator(e) => write!(f, "locator: {e}"),
            RunnerError::Kernel(e) => write!(f, "kernel: {e}"),
            RunnerError::Post(e) => write!(f, "post: {e}"),
            RunnerError::Guard(msg) => write!(f, "guard: {msg}"),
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

impl From<PostError> for RunnerError {
    fn from(e: PostError) -> Self {
        RunnerError::Post(e)
    }
}
