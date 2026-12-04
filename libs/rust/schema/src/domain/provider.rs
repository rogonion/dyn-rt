//! The [`SchemaProvider`] PORT (server/hub role): supplies the validator and
//! converter registries. Both are jsonpath-notebook registries
//! ([`PathNotebookRegistry`] — a `PathRegistry<EntityMap>` of references +
//! the executing `NotebookRuntime`); the metadatamodel supplies its own.

use dyn_rt_jsonpath_notebook::domain::PathNotebookRegistry;

/// Port: supplies the validator and converter registries (with setters, so
/// callers can override them — e.g. the metadatamodel supplies its own).
pub trait SchemaProvider {
    fn validators(&self) -> &dyn PathNotebookRegistry;

    fn converters(&self) -> &dyn PathNotebookRegistry;

    fn set_validators(&mut self, validators: Box<dyn PathNotebookRegistry>);

    fn set_converters(&mut self, converters: Box<dyn PathNotebookRegistry>);
}
