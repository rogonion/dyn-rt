//! The reference vocabulary + the [`PathNotebookRegistry`] port.
//!
//! A **locator reference** is an open `EntityMap` that a [`Locator`] resolves
//! into a cell. Standard keys (re-exported from notebook-runtime's key
//! registry): `scheme` (how to resolve), scheme-specific props (`fn`, `args`,
//! `cell`, `uri`, …), and the OPTIONAL ordered routing hints `locators` /
//! `kernels` (arrays of port `id()`s) which the polyglot adapters route on and
//! which are stamped into the cell (`metadata.dynrt.locators`/`kernels`) so
//! they track all the way to `execute`.

use async_trait::async_trait;
use dyn_rt_jupyter_notebook_runtime::adapters::kernel::keys::{
    REF_KERNELS, REF_LOCATORS, REF_SCHEME,
};
use dyn_rt_jupyter_notebook_runtime::domain::{
    EntityMap, LocatorError, NotebookRuntime, NotebookRuntimeError,
};
use dyn_rt_path::domain::{MatchHit, PathEntry, PathRegistry, RecursiveDescentSegments};

pub use dyn_rt_jupyter_notebook_runtime::adapters::kernel::keys::{SCHEME_CELL, SCHEME_FN};

/// The scheme key of a reference (re-exported for one-import convenience).
pub const REFERENCE_SCHEME: &str = REF_SCHEME;
/// Ordered locator-id hint key of a reference.
pub const REFERENCE_LOCATORS: &str = REF_LOCATORS;
/// Ordered kernel-id hint key of a reference.
pub const REFERENCE_KERNELS: &str = REF_KERNELS;

/// Port: a registry of locator references (JSONPath pattern → reference
/// entity) plus the notebook runtime that executes them, plus an OPTIONAL
/// explicit default reference.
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

    /// The runtime that locates + executes references.
    fn runtime(&self) -> &dyn NotebookRuntime;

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

    /// Locate + execute the best-matching reference for `path` (with `args`
    /// embedded at `cell.metadata.dynrt.args` when given). When no pattern
    /// matches, `include_default` triggers the explicit
    /// [`PathNotebookRegistry::default_reference`] slot (if set); otherwise
    /// the lookup is a `LocatorError::NotFound`.
    async fn run_at(
        &self,
        path: &RecursiveDescentSegments,
        args: Option<&EntityMap>,
        include_default: bool,
    ) -> Result<EntityMap, NotebookRuntimeError> {
        let reference = match self.reference_at(path) {
            Some(entry) => &entry.value,
            None => match (include_default, self.default_reference()) {
                (true, Some(default)) => default,
                _ => {
                    return Err(NotebookRuntimeError::Locator(LocatorError::NotFound(
                        path.to_string(),
                    )));
                }
            },
        };
        match args {
            Some(args) => self.runtime().run_with_args(reference, args).await,
            None => self.runtime().run(reference).await,
        }
    }
}
