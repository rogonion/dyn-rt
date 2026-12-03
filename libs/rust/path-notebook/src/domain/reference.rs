//! The reference vocabulary + the [`PathNotebookRegistry`] and
//! [`ReferenceExecutor`] ports (ADR 0013, amended by ADR 0018 amendment 3).
//!
//! A **reference** is an open `EntityMap` describing HOW to execute something
//! at a path — never the notebook itself. Standard keys: `scheme` (`"fn"` |
//! `"cell"`), scheme-specific props (`fn`, `args`, `notebook`, `cell`, …).
//! Execution is a FRAME, not an in-process call: the [`ReferenceExecutor`]
//! adapter (e.g. `adapters::channel::ChannelReferenceExecutor`) turns the
//! reference into an `execute_request` (`metadata.dynrt {fn, args}` for `fn`
//! refs, `content.cell_id` for `cell` refs) sent through the server to a
//! kernel, and reads the result entity from the correlated `execute_reply`
//! (`dynrt.result`).

use std::fmt;

use async_trait::async_trait;
use dyn_rt_path::domain::{MatchHit, PathEntry, PathRegistry, RecursiveDescentSegments};
use dyn_rt_reflect::EntityMap;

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

// -- ports ---------------------------------------------------------------------

/// Executes ONE reference. The adapter turns the reference into protocol
/// frames (over a client channel to the server) and returns the result
/// entity from the correlated reply.
#[async_trait(?Send)]
pub trait ReferenceExecutor {
    async fn execute(
        &self,
        reference: &EntityMap,
        args: Option<&EntityMap>,
    ) -> Result<EntityMap, PathNotebookError>;
}

/// Port: a registry of references (JSONPath pattern → reference entity) plus
/// the executor that runs them, plus an OPTIONAL explicit default reference.
///
/// The use cases are default methods on the port — there is no application
/// layer. `references_at` returns ALL pattern matches in score order (best
/// first) — that is the try-all walk order. NOTE: a root-level pattern (`$`,
/// `$[*]`) is NOT a "default" — it is just the least specific pattern; a
/// default is only ever the explicit [`PathNotebookRegistry::default_reference`]
/// slot, triggered by the consumer (e.g. via `run_at`'s `include_default`
/// flag), never inferred from `$`/`*`.
#[async_trait(?Send)]
pub trait PathNotebookRegistry {
    /// The path → reference registry.
    fn registry(&self) -> &dyn PathRegistry<EntityMap>;

    /// The executor that runs references (as frames through the server).
    fn executor(&self) -> &dyn ReferenceExecutor;

    /// The explicit default reference, if the implementation has one.
    /// Default: `None` — there is no implicit default.
    fn default_reference(&self) -> Option<&EntityMap> {
        None
    }

    /// All references whose pattern matches `path`, best score first
    /// (resolved to entries, with their match hits).
    fn references_at<'a>(
        &'a self,
        path: &'a RecursiveDescentSegments,
    ) -> Vec<(&'a PathEntry<EntityMap>, MatchHit)> {
        let registry = self.registry();
        registry
            .lineage()
            .matching(path)
            .into_iter()
            .filter_map(|hit| registry.get(&hit.name).map(|entry| (entry, hit)))
            .collect()
    }

    /// The best-matching reference entry for `path`, if any pattern matches.
    fn reference_at<'a>(
        &'a self,
        path: &'a RecursiveDescentSegments,
    ) -> Option<&'a PathEntry<EntityMap>> {
        self.references_at(path)
            .into_iter()
            .next()
            .map(|(entry, _)| entry)
    }

    /// Execute the best-matching reference for `path` (with `args` passed to
    /// the executor). When no pattern matches, `include_default` triggers the
    /// explicit [`PathNotebookRegistry::default_reference`] slot (if set);
    /// otherwise the lookup is a [`PathNotebookError::NotFound`].
    async fn run_at(
        &self,
        path: &RecursiveDescentSegments,
        args: Option<&EntityMap>,
        include_default: bool,
    ) -> Result<EntityMap, PathNotebookError> {
        let reference = match self.reference_at(path) {
            Some(entry) => &entry.value,
            None => match (include_default, self.default_reference()) {
                (true, Some(default)) => default,
                _ => return Err(PathNotebookError::NotFound(path.to_string())),
            },
        };
        self.executor().execute(reference, args).await
    }
}
