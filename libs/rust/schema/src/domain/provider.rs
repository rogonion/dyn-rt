//! The [`SchemaProvider`] PORT (server/hub role): supplies the validator and
//! converter registries. Both are jsonpath-notebook registries
//! ([`ContentsService`] — a `PathRegistry<EntityMap>` of references +
//! the executing `NotebookRuntime`); the metadatamodel supplies its own.

use dyn_rt_jsonpath_notebook::domain::ContentsService;

/// Port: supplies the validator and converter registries (with setters, so
/// callers can override them — e.g. the metadatamodel supplies its own).
pub trait SchemaProvider {
    fn validators(&self) -> &dyn ContentsService;

    fn converters(&self) -> &dyn ContentsService;

    fn set_validators(&mut self, validators: Box<dyn ContentsService>);

    fn set_converters(&mut self, converters: Box<dyn ContentsService>);
}
