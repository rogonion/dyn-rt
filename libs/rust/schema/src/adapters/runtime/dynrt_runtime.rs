//! `DynRtSchemaRuntime` (ADR 0014): the reference `SchemaRuntime` adapter —
//! a `SchemaProvider` holding the two jsonpath-notebook registries (validators,
//! converters), each a `JsonPathContentsService`. Schema never overrides
//! `NotebookRuntime`: `with_fn` wires the common in-process setup — both
//! registries share ONE fn registry (the `FnSource`'s, shared via clone), ONE
//! `FnKernel` (via `SharedKernel`), and ONE default `DynRtNotebookRuntime`
//! instance (ADR 0011 amendment 20).

use dyn_rt_jsonpath_notebook::domain::PathContentsService;

#[cfg(feature = "rust-fn")]
use dyn_rt_jsonpath_notebook::adapters::JsonPathContentsService;
#[cfg(feature = "rust-fn")]
use dyn_rt_notebook_runtime::adapters::runtimes::{DynRtNotebookRuntime, SharedKernel};
#[cfg(feature = "rust-fn")]
use dyn_rt_notebook_runtime::domain::Kernel;
#[cfg(feature = "rust-fn")]
use dyn_rt_rust_fn::{FnKernel, FnSource};
#[cfg(feature = "rust-fn")]
use std::rc::Rc;

use crate::domain::{SchemaProvider, SchemaRuntime};

/// The reference `SchemaProvider`: two jsonpath-notebook registries.
pub struct DynRtSchemaProvider {
    validators: Box<dyn PathContentsService>,
    converters: Box<dyn PathContentsService>,
}

impl DynRtSchemaProvider {
    pub fn new(
        validators: Box<dyn PathContentsService>,
        converters: Box<dyn PathContentsService>,
    ) -> Self {
        DynRtSchemaProvider {
            validators,
            converters,
        }
    }
}

impl SchemaProvider for DynRtSchemaProvider {
    fn validators(&self) -> &dyn PathContentsService {
        &*self.validators
    }

    fn converters(&self) -> &dyn PathContentsService {
        &*self.converters
    }

    fn set_validators(&mut self, validators: Box<dyn PathContentsService>) {
        self.validators = validators;
    }

    fn set_converters(&mut self, converters: Box<dyn PathContentsService>) {
        self.converters = converters;
    }
}

/// The reference `SchemaRuntime`: a provider, with the default use cases on
/// the port. `set_provider` swaps the whole provider (e.g. the metadatamodel's).
/// It holds NO notebook runtime of its own — execution delegates through the
/// provider's two jsonpath-notebook registries, each of which holds the one
/// shared runtime implementation (`DynRtNotebookRuntime`).
pub struct DynRtSchemaRuntime {
    provider: Box<dyn SchemaProvider>,
}

impl DynRtSchemaRuntime {
    pub fn new(
        validators: Box<dyn PathContentsService>,
        converters: Box<dyn PathContentsService>,
    ) -> Self {
        DynRtSchemaRuntime {
            provider: Box::new(DynRtSchemaProvider::new(validators, converters)),
        }
    }

    /// The one default `NotebookRuntime` both registries execute through when
    /// built via `with_fn`/`with_fn_ports` (schema never overrides
    /// `NotebookRuntime` — it overrides the CONTENTS port with its two
    /// registries and adds the `SchemaRuntime` methods on top).
    pub fn runtime(&self) -> &dyn dyn_rt_notebook_runtime::domain::NotebookRuntime {
        self.provider().validators().runtime()
    }

    /// The in-process default: both registries resolve `{scheme: "fn", fn: slug,
    /// args}` references through ONE shared fn registry (the `FnSource`'s —
    /// clones share it) and execute the cell-carried pointer with ONE shared
    /// `FnKernel` — all on ONE shared default `DynRtNotebookRuntime`
    /// (ADR 0011 amendment 20).
    #[cfg(feature = "rust-fn")]
    pub fn with_fn(fn_source: FnSource) -> Self {
        Self::with_fn_ports(fn_source, FnKernel::new())
    }

    /// The in-process setup with a custom fn kernel (e.g. with capabilities):
    /// same shared fn registry in the source, your kernel executing — both
    /// registries share ONE default runtime instance.
    #[cfg(feature = "rust-fn")]
    pub fn with_fn_ports(fn_source: FnSource, kernel: FnKernel) -> Self {
        let kernel: Rc<dyn Kernel> = Rc::new(SharedKernel::new(Rc::new(kernel)));
        let runtime = Rc::new(DynRtNotebookRuntime::with_contents(
            fn_source.clone(),
            fn_source,
            SharedKernel::new(kernel.clone()),
        ));
        let make_registry = |runtime: &Rc<DynRtNotebookRuntime>| -> Box<dyn PathContentsService> {
            Box::new(JsonPathContentsService::with_shared_runtime(
                runtime.clone(),
            ))
        };
        Self::new(make_registry(&runtime), make_registry(&runtime))
    }
}

impl SchemaRuntime for DynRtSchemaRuntime {
    fn provider(&self) -> &dyn SchemaProvider {
        &*self.provider
    }

    fn set_provider(&mut self, provider: Box<dyn SchemaProvider>) {
        self.provider = provider;
    }
}
