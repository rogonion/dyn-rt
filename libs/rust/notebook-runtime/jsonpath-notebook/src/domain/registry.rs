//! The [`ContentsService`] PORT (ADR 0013, reframed): the path-keyed CONTENTS
//! SERVICE — a registry of source references (JSONPath pattern → reference
//! entity, the "contents") plus the notebook runtime whose SOURCE registry
//! retrieves cells from those references and whose kernels execute them, plus
//! an OPTIONAL explicit default reference. This is the module's only port —
//! the reference vocabulary lives in [`super::reference`], the contents/
//! executor adapters in `adapters/registry/`.
//!
//! The contents service supports CRUD on its store: `save`/`delete` entries
//! through `registry_mut()` (register_ref/remove on the composed adapter),
//! read them via `references_at`/`reference_at`/`cell_at`, and execute via
//! `run_at`/`run_at_events`.

use async_trait::async_trait;
use dyn_rt_jsonpath::domain::{MatchHit, PathEntry, PathRegistry, RecursiveDescentSegments};
use dyn_rt_notebook_runtime::domain::{
    EntityMap, NotebookRuntime, NotebookRuntimeError, SourceError,
};

/// Port: the path-keyed contents service — a registry of source references
/// (JSONPath pattern → reference entity) plus the notebook runtime that
/// retrieves + executes them, plus an OPTIONAL explicit default reference.
///
/// The use cases are default methods on the port — there is no application
/// layer. `references_at` returns ALL pattern matches in score order (best
/// first) — that is the try-all walk order. NOTE: a root-level pattern (`$`,
/// `$[*]`) is NOT a "default" — it is just the least specific pattern; a
/// default is only ever the explicit [`ContentsService::default_reference`]
/// slot, triggered by the consumer (e.g. via `run_at`'s `include_default`
/// flag), never inferred from `$`/`*`.
#[async_trait(?Send)]
pub trait ContentsService {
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
    /// explicit default when `include_default`, else `SourceError::NotFound`.
    fn resolve_reference<'a>(
        &'a self,
        path: &RecursiveDescentSegments,
        include_default: bool,
    ) -> Result<&'a EntityMap, NotebookRuntimeError> {
        match self.reference_at(path) {
            Some(entry) => Ok(&entry.value),
            None => match (include_default, self.default_reference()) {
                (true, Some(default)) => Ok(default),
                _ => Err(NotebookRuntimeError::Source(SourceError::NotFound(
                    path.to_string(),
                ))),
            },
        }
    }

    /// Retrieve the CELL stored at `path` (the contents-service read): resolve
    /// the best-matching reference (or the explicit default when
    /// `include_default`), then retrieve the cell through the runtime's
    /// source registry (`NotebookRuntime::source().retrieve(…)`).
    async fn cell_at(
        &self,
        path: &RecursiveDescentSegments,
        include_default: bool,
    ) -> Result<EntityMap, NotebookRuntimeError> {
        let reference = self.resolve_reference(path, include_default)?;
        Ok(self.runtime().source().retrieve(reference).await?)
    }

    /// Retrieve + execute the best-matching reference for `path` (with `args`
    /// embedded at `cell.metadata.dynrt.args` when given). When no pattern
    /// matches, `include_default` triggers the explicit
    /// [`ContentsService::default_reference`] slot (if set); otherwise
    /// the lookup is a `SourceError::NotFound`.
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
