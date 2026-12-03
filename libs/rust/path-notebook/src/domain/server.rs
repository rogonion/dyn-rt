//! The SERVER/provider face of path-notebook (mirrors jupyter-notebook-runtime's
//! `domain::server`): the [`PathNotebookRegistry`] port — a path → reference
//! registry plus the executor that runs the references, plus an OPTIONAL
//! explicit default reference. Adapters: `adapters::server::composed`.

use async_trait::async_trait;
use dyn_rt_path::{MatchHit, PathEntry, PathRegistry, RecursiveDescentSegments};
use dyn_rt_reflect::EntityMap;

use super::client::ReferenceExecutor;
use super::reference::PathNotebookError;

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
            .collect::<Vec<_>>()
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
