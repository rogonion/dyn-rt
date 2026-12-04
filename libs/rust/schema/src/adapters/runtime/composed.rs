//! `ComposedSchemaRuntime` (ADR 0014): the reference `SchemaRuntime` adapter —
//! a `SchemaProvider` holding the two jsonpath-notebook registries (validators,
//! converters), each a `ComposedPathNotebookRuntime`. `with_fn_kernel` wires
//! the common in-process setup: both registries share ONE `FnKernel` (fn slug
//! registry) through a `SharedDispatcher` in each registry's default runtime.

use dyn_rt_jsonpath_notebook::domain::PathNotebookRegistry;

#[cfg(feature = "rust-fn")]
use dyn_rt_jsonpath_notebook::adapters::{CellRefLocator, ComposedPathNotebookRuntime};
#[cfg(feature = "rust-fn")]
use dyn_rt_notebook_runtime::adapters::runtimes::SharedDispatcher;
#[cfg(feature = "rust-fn")]
use dyn_rt_notebook_runtime::domain::KernelDispatcher;
#[cfg(feature = "rust-fn")]
use dyn_rt_rust_fn::FnKernel;
#[cfg(feature = "rust-fn")]
use std::rc::Rc;

use crate::domain::{SchemaProvider, SchemaRuntime};

/// The reference `SchemaProvider`: two jsonpath-notebook registries.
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
    /// `FnKernel` (references `{scheme: "fn", fn: slug, args}` located by
    /// `CellRefLocator`), registered into each registry's default runtime via
    /// a `SharedDispatcher` so the fn slug registry is shared, not copied.
    #[cfg(feature = "rust-fn")]
    pub fn with_fn_kernel(kernel: FnKernel) -> Self {
        let kernel: Rc<dyn KernelDispatcher> = Rc::new(kernel);
        let make_registry = |kernel: &Rc<dyn KernelDispatcher>| -> Box<dyn PathNotebookRegistry> {
            Box::new(ComposedPathNotebookRuntime::new(
                CellRefLocator::new(),
                SharedDispatcher::new(kernel.clone()),
            ))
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
