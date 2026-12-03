//! The SHARED reference vocabulary (ADR 0013, amended by ADR 0018 amendment 3)
//! — the role-less contract, like the wire layer in jupyter-notebook-runtime:
//! reference keys, scheme constants, and the module's error enum. The PORTS
//! live in the role folders: `client.rs` ([`super::client::ReferenceExecutor`]
//! — executes one reference by sending frames) and `server.rs`
//! ([`super::server::PathNotebookRegistry`] — the registry + executor +
//! default); `kernel.rs` maps a reference to the kernel-bound frame.
//!
//! A **reference** is an open `EntityMap` describing HOW to execute something
//! at a path — never the notebook itself. Standard keys: `scheme` (`"fn"` |
//! `"cell"`), scheme-specific props (`fn`, `args`, `notebook`, `cell`, …).

use std::fmt;

// -- reference vocabulary keys -------------------------------------------------

/// The scheme key of a reference.
pub const REFERENCE_SCHEME: &str = "scheme";
/// Scheme: an fn-registry slug reference (`{scheme: "fn", fn: "slug", args?}`).
pub const SCHEME_FN: &str = "fn";
/// Scheme: a cell in a stored notebook (`{scheme: "cell", notebook?, cell}`).
pub const SCHEME_CELL: &str = "cell";
/// The fn slug prop of an `fn` reference.
pub const REF_FN: &str = "fn";
/// The args prop of a reference (merged under the call-time args on execute).
pub const REF_ARGS: &str = "args";
/// The notebook path prop of a `cell` reference.
pub const REF_NOTEBOOK: &str = "notebook";
/// The cell id prop of a `cell` reference (resolved by the server via
/// `content.cell_id` → `cell_by_id` in the stored document).
pub const REF_CELL: &str = "cell";

// -- error ---------------------------------------------------------------------

/// The closed error enum of the path-notebook module (ADR 0002).
#[non_exhaustive]
#[derive(Debug)]
pub enum PathNotebookError {
    /// No reference matched the path (and no default was triggered).
    NotFound(String),
    /// The reference's scheme is not supported by the executor.
    UnsupportedScheme(String),
    /// The execution frame round trip failed (kernel error reply, send error).
    ExecutionFailed(String),
    /// The correlated `execute_reply` did not arrive before the deadline.
    Timeout(String),
    /// Adapter-defined failure, boxed; downcast via `Error::source()`.
    Adapter(Box<dyn std::error::Error>),
}

impl fmt::Display for PathNotebookError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            PathNotebookError::NotFound(msg) => write!(f, "reference not found: {msg}"),
            PathNotebookError::UnsupportedScheme(scheme) => {
                write!(f, "unsupported reference scheme: {scheme:?}")
            }
            PathNotebookError::ExecutionFailed(msg) => write!(f, "execution failed: {msg}"),
            PathNotebookError::Timeout(msg) => write!(f, "reply deadline exceeded: {msg}"),
            PathNotebookError::Adapter(err) => write!(f, "adapter error: {err}"),
        }
    }
}

impl std::error::Error for PathNotebookError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            PathNotebookError::Adapter(err) => Some(err.as_ref()),
            _ => None,
        }
    }
}
