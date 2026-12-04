//! The [`SchemaProvider`] PORT (server/hub role): supplies the validator and
//! converter registries. Both are jsonpath-notebook registries
//! ([`PathContentsService`] — a `PathRegistry<EntityMap>` of references +
//! the executing `NotebookRuntime`); the metadatamodel supplies its own.

use dyn_rt_jsonpath_notebook::domain::PathContentsService;

/// Port: supplies the validator and converter registries (with setters, so
/// callers can override them — e.g. the metadatamodel supplies its own).
pub trait SchemaProvider {
    fn validators(&self) -> &dyn PathContentsService;

    fn converters(&self) -> &dyn PathContentsService;

    fn set_validators(&mut self, validators: Box<dyn PathContentsService>);

    fn set_converters(&mut self, converters: Box<dyn PathContentsService>);
}
