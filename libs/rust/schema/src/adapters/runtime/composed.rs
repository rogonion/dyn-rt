//! `ComposedSchemaRuntime` (ADR 0014): the reference `SchemaRuntime` adapter —
//! a `SchemaProvider` holding the two jsonpath-notebook registries (validators,
//! converters), each a `ComposedPathNotebookRuntime`. `with_fn` wires the common
//! in-process setup: both registries share ONE fn registry (the `FnLocator`'s,
//! shared via clone — ADR 0011 amendment 15) and ONE `FnKernel` (through a
//! `SharedDispatcher` in each registry's default runtime).

use dyn_rt_jsonpath_notebook::domain::PathNotebookRegistry;

#[cfg(feature = "rust-fn")]
use dyn_rt_jsonpath_notebook::adapters::ComposedPathNotebookRuntime;
#[cfg(feature = "rust-fn")]
use dyn_rt_notebook_runtime::adapters::runtimes::SharedDispatcher;
#[cfg(feature = "rust-fn")]
use dyn_rt_notebook_runtime::domain::KernelDispatcher;
#[cfg(feature = "rust-fn")]
use dyn_rt_rust_fn::{FnKernel, FnLocator};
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
/// It holds NO notebook runtime of its own — execution delegates through the
/// provider's two jsonpath-notebook registries, each of which holds the one
/// shared runtime implementation (`ComposedNotebookRuntime`).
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

    /// The in-process default: both registries resolve `{scheme: "fn", fn: slug,
    /// args}` references through ONE shared fn registry (the `FnLocator`'s —
    /// clones share it) and execute the cell-carried pointer with ONE shared
    /// `FnKernel` (via a `SharedDispatcher` in each registry's default runtime).
    #[cfg(feature = "rust-fn")]
    pub fn with_fn(fn_locator: FnLocator) -> Self {
        Self::with_fn_ports(fn_locator, FnKernel::new())
    }

    /// The in-process setup with a custom fn kernel (e.g. with capabilities):
    /// same shared fn registry in the locator, your kernel executing.
    #[cfg(feature = "rust-fn")]
    pub fn with_fn_ports(fn_locator: FnLocator, kernel: FnKernel) -> Self {
        let kernel: Rc<dyn KernelDispatcher> = Rc::new(kernel);
        let make_registry = |locator: &FnLocator,
                             kernel: &Rc<dyn KernelDispatcher>|
         -> Box<dyn PathNotebookRegistry> {
            Box::new(ComposedPathNotebookRuntime::with_fn_ports(
                locator.clone(),
                SharedDispatcher::new(kernel.clone()),
            ))
        };
        Self::new(
            make_registry(&fn_locator, &kernel),
            make_registry(&fn_locator, &kernel),
        )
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
