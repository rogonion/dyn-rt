//! The [`PathNotebookRegistry`] PORT: a registry of locator references
//! (JSONPath pattern → reference entity) plus the notebook runtime that
//! executes them, plus an OPTIONAL explicit default reference. This is the
//! module's only port — the reference vocabulary lives in
//! [`super::reference`], the registry/executor adapters in
//! `adapters/registry/`.

use async_trait::async_trait;
use dyn_rt_jsonpath::domain::{MatchHit, PathEntry, PathRegistry, RecursiveDescentSegments};
use dyn_rt_notebook_runtime::domain::{
    EntityMap, LocatorError, NotebookRuntime, NotebookRuntimeError,
};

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
        path: &RecursiveDescentSegments,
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
        path: &RecursiveDescentSegments,
    ) -> Option<&'a PathEntry<EntityMap>> {
        self.references_at(path)
            .into_iter()
            .next()
            .map(|(entry, _)| entry)
    }

    /// Resolve the reference to run for `path`: the best match, else the
    /// explicit default when `include_default`, else `LocatorError::NotFound`.
    fn resolve_reference<'a>(
        &'a self,
        path: &RecursiveDescentSegments,
        include_default: bool,
    ) -> Result<&'a EntityMap, NotebookRuntimeError> {
        match self.reference_at(path) {
            Some(entry) => Ok(&entry.value),
            None => match (include_default, self.default_reference()) {
                (true, Some(default)) => Ok(default),
                _ => Err(NotebookRuntimeError::Locator(LocatorError::NotFound(
                    path.to_string(),
                ))),
            },
        }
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
        let reference = self.resolve_reference(path, include_default)?;
        match args {
            Some(args) => self.runtime().run_with_args(reference, args).await,
            None => self.runtime().run(reference).await,
        }
    }

    /// `run_at` with streaming: same resolution, but the execution's outputs
    /// stream as [`EventSink`] events (see `NotebookRuntime::run_events` /
    /// `run_with_args_events`).
    async fn run_at_events(
        &self,
        path: &RecursiveDescentSegments,
        args: Option<&EntityMap>,
        include_default: bool,
        sink: &dyn dyn_rt_notebook_runtime::domain::ports::channel::EventSink,
    ) -> Result<EntityMap, NotebookRuntimeError> {
        let reference = self.resolve_reference(path, include_default)?;
        match args {
            Some(args) => {
                self.runtime()
                    .run_with_args_events(reference, args, sink)
                    .await
            }
            None => self.runtime().run_events(reference, sink).await,
        }
    }
}
