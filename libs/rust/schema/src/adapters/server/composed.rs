//! `ComposedSchemaRuntime` (ADR 0014, amended by ADR 0018 amendment 3): the
//! reference `SchemaRuntime` adapter — a `SchemaProvider` holding the two
//! path-notebook registries (validators, converters), each a
//! `ComposedPathNotebookRuntime`. `with_executor` wires the common setup:
//! both registries share ONE `ReferenceExecutor` (e.g. a
//! `ChannelReferenceExecutor` over a client channel to the composed server's
//! fn kernel), so every entry executes as an `execute_request` frame.

use std::rc::Rc;

use dyn_rt_path_notebook::adapters::ComposedPathNotebookRuntime;
use dyn_rt_path_notebook::domain::{PathNotebookRegistry, ReferenceExecutor};

use crate::domain::{SchemaProvider, SchemaRuntime};

/// The reference `SchemaProvider`: two path-notebook registries.
pub struct ComposedSchemaProvider {
    validators: Box<dyn PathNotebookRegistry>,
    converters: Box<dyn PathNotebookRegistry>,
}

impl ComposedSchemaProvider {
    pub fn new(
        validators: Box<dyn PathNotebookRegistry>,
        converters: Box<dyn PathNotebookRegistry>,
    ) -> Self {
        ComposedSchemaProvider {
            validators,
            converters,
        }
    }
}

impl SchemaProvider for ComposedSchemaProvider {
    fn validators(&self) -> &dyn PathNotebookRegistry {
        &*self.validators
    }

    fn converters(&self) -> &dyn PathNotebookRegistry {
        &*self.converters
    }

    fn set_validators(&mut self, validators: Box<dyn PathNotebookRegistry>) {
        self.validators = validators;
    }

    fn set_converters(&mut self, converters: Box<dyn PathNotebookRegistry>) {
        self.converters = converters;
    }
}

/// The reference `SchemaRuntime`: a provider, with the default use cases on
/// the port. `set_provider` swaps the whole provider (e.g. the metadatamodel's).
pub struct ComposedSchemaRuntime {
    provider: Box<dyn SchemaProvider>,
}

impl ComposedSchemaRuntime {
    pub fn new(
        validators: Box<dyn PathNotebookRegistry>,
        converters: Box<dyn PathNotebookRegistry>,
    ) -> Self {
        ComposedSchemaRuntime {
            provider: Box::new(ComposedSchemaProvider::new(validators, converters)),
        }
    }

    /// The common setup: both registries run entries through ONE shared
    /// executor (references `{scheme: "fn", fn: slug, args}` execute as frames
    /// over the client channel to the server's fn kernel).
    pub fn with_executor(executor: Rc<dyn ReferenceExecutor>) -> Self {
        let make_registry = || -> Box<dyn PathNotebookRegistry> {
            Box::new(ComposedPathNotebookRuntime::new(executor.clone()))
        };
        Self::new(make_registry(), make_registry())
    }
}

impl SchemaRuntime for ComposedSchemaRuntime {
    fn provider(&self) -> &dyn SchemaProvider {
        &*self.provider
    }

    fn set_provider(&mut self, provider: Box<dyn SchemaProvider>) {
        self.provider = provider;
    }
}
