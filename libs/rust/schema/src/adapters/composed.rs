//! `ComposedSchemaRuntime` (ADR 0014): the reference `SchemaRuntime` adapter —
//! a `SchemaProvider` holding the two path-notebook registries (validators,
//! converters), each a `ComposedPathNotebookRuntime`. `with_fn_kernel` wires
//! the common in-process setup: both registries share ONE `FnKernel` (fn slug
//! registry) behind polyglot dispatchers.

use dyn_rt_path_notebook::domain::PathNotebookRegistry;

#[cfg(feature = "fn")]
use dyn_rt_jupyter_notebook_runtime::adapters::kernel::fn_kernel::FnKernel;
#[cfg(feature = "fn")]
use dyn_rt_jupyter_notebook_runtime::adapters::kernel::fn_locator::FN_ID;
#[cfg(feature = "fn")]
use dyn_rt_path_notebook::adapters::{
    CELL_REF_ID, CellRefLocator, ComposedPathNotebookRuntime, PolyglotKernelDispatcher,
    PolyglotLocator,
};
#[cfg(feature = "fn")]
use std::rc::Rc;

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

    /// The in-process default: both registries run fn handlers from ONE shared
    /// `FnKernel` (references `{scheme: "fn", fn: slug, args}` via the polyglot
    /// locator/dispatcher wiring).
    #[cfg(feature = "fn")]
    pub fn with_fn_kernel(kernel: FnKernel) -> Self {
        let kernel: Rc<FnKernel> = Rc::new(kernel);
        let make_registry = |kernel: &Rc<FnKernel>| -> Box<dyn PathNotebookRegistry> {
            let locator = PolyglotLocator::new()
                .register(CellRefLocator::new())
                .with_default(CELL_REF_ID);
            let dispatcher = PolyglotKernelDispatcher::new()
                .register_shared(FN_ID, kernel.clone())
                .with_default(FN_ID);
            Box::new(ComposedPathNotebookRuntime::new(locator, dispatcher))
        };
        Self::new(make_registry(&kernel), make_registry(&kernel))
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
