//! The SERVER/hub face of schema (role split per ADR 0018 amendment 5): the
//! [`SchemaProvider`] port — supplies the validator and converter registries.
//! Both are path-notebook registries ([`PathNotebookRegistry`] — a
//! `PathRegistry<EntityMap>` of references + the executing
//! `ReferenceExecutor`); the metadatamodel supplies its own.

use dyn_rt_path_notebook::domain::PathNotebookRegistry;

/// Port: supplies the validator and converter registries (with setters, so
/// callers can override them — e.g. the metadatamodel supplies its own).
pub trait SchemaProvider {
    fn validators(&self) -> &dyn PathNotebookRegistry;

    fn converters(&self) -> &dyn PathNotebookRegistry;

    fn set_validators(&mut self, validators: Box<dyn PathNotebookRegistry>);

    fn set_converters(&mut self, converters: Box<dyn PathNotebookRegistry>);
}
