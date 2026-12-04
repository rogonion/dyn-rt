//! `ComposedNotebookRuntime` (ADR 0011, amendments 11/18/19): the ONE default
//! runtime — pure coordination (`locate → dispatch → execute/report`)
//! COMPOSED OF the three default registries: `SourceRegistry` (returned by
//! `source()`), `ContentsRegistry` (returned by `contents()`, with fallback to
//! the source registry), and `KernelRegistry` (returned by `dispatcher()`, and
//! by `cell_executor()` unless a custom executor is set). The runtime itself
//! implements ONLY `NotebookRuntime` — the port registries do the routing, so
//! the overridden parts are exactly the three registry adapters.
//!
//! Routing hints (reference → cell via `metadata.dynrt.*`, array order =
//! importance): ordered id hints `sources` / `contents` / `kernels`, then
//! `scheme`, then `language`, then ordered `tags`, then ordered
//! `capabilities`, then the default port. The resolved ids are stamped back
//! into the cell (`metadata.dynrt.source` / `.content` / `.kernel`) so
//! `execute` re-reads the resolution from `prepare`.
//!
//! The registry-like `NotebookRuntime::register_*` / `unregister_*` /
//! `list_*` / `set_default_*` methods delegate to the registries (the port's
//! default bodies are `NotImplemented`). `new()` starts empty; `with(source,
//! kernel)` registers one of each and makes them the defaults;
//! `with_contents(contents, source, kernel)` also registers a contents
//! service. `set_cell_executor` swaps in a custom executor (caching,
//! metering, DAG-driving, …) without touching the registries.

use std::rc::Rc;

use async_trait::async_trait;
use dyn_rt_reflect::EntityMap;

use crate::adapters::contents::ContentsRegistry;
use crate::adapters::dispatchers::KernelRegistry;
use crate::adapters::sources::SourceRegistry;
use crate::domain::{
    ContentsError, ContentsService, Kernel, KernelDispatcher, NotebookCellExecutor,
    NotebookRuntime, NotebookRuntimeError, SourceError, SourceService,
};

/// The default runtime: the three default registries + an optional custom
/// cell executor / dispatcher override.
pub struct ComposedNotebookRuntime {
    sources: Rc<SourceRegistry>,
    contents: Rc<ContentsRegistry>,
    kernels: Rc<KernelRegistry>,
    custom_executor: Option<Box<dyn NotebookCellExecutor>>,
    custom_dispatcher: Option<Box<dyn KernelDispatcher>>,
}

impl ComposedNotebookRuntime {
    /// An empty runtime — register sources/contents/kernels via the port methods.
    pub fn new() -> Self {
        let sources = Rc::new(SourceRegistry::new());
        let contents = Rc::new(ContentsRegistry::new(sources.clone()));
        ComposedNotebookRuntime {
            sources,
            contents,
            kernels: Rc::new(KernelRegistry::new()),
            custom_executor: None,
            custom_dispatcher: None,
        }
    }

    /// Register one source + one kernel and make them the defaults.
    pub fn with<S: SourceService + 'static, K: Kernel + 'static>(source: S, kernel: K) -> Self {
        let runtime = Self::new();
        runtime.sources.register_default(Box::new(source));
        runtime.kernels.register_default(Rc::new(kernel));
        runtime
    }

    /// Register one contents service + one source + one kernel, making them
    /// the defaults (the contents service curates references; lookups fall
    /// back to the source registry when no contents service claims them).
    pub fn with_contents<
        C: ContentsService + 'static,
        S: SourceService + 'static,
        K: Kernel + 'static,
    >(
        contents: C,
        source: S,
        kernel: K,
    ) -> Self {
        let runtime = Self::with(source, kernel);
        runtime.contents.register_default(Rc::new(contents));
        runtime
    }

    /// The source registry (direct management access).
    pub fn sources(&self) -> &Rc<SourceRegistry> {
        &self.sources
    }

    /// The contents registry (direct management access).
    pub fn contents_registry(&self) -> &Rc<ContentsRegistry> {
        &self.contents
    }

    /// The kernel registry (direct management access).
    pub fn kernels(&self) -> &Rc<KernelRegistry> {
        &self.kernels
    }
}

impl Default for ComposedNotebookRuntime {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait(?Send)]
impl NotebookRuntime for ComposedNotebookRuntime {
    fn id(&self) -> &str {
        "composed"
    }

    fn source(&self) -> &dyn SourceService {
        &*self.sources
    }

    fn contents(&self) -> &dyn ContentsService {
        &*self.contents
    }

    fn dispatcher(&self) -> &dyn KernelDispatcher {
        match &self.custom_dispatcher {
            Some(dispatcher) => &**dispatcher,
            None => &*self.kernels,
        }
    }

    fn cell_executor(&self) -> &dyn NotebookCellExecutor {
        if let Some(executor) = &self.custom_executor {
            return &**executor;
        }
        if let Some(dispatcher) = &self.custom_dispatcher {
            // Box<dyn KernelDispatcher> is a dispatcher, hence (blanket) an executor
            return dispatcher;
        }
        &*self.kernels
    }

    fn set_source(&mut self, source: Box<dyn SourceService>) {
        // register (override same id) + make default
        self.sources.register_default(source);
    }

    fn set_contents(&mut self, contents: Box<dyn ContentsService>) {
        self.contents.register_default(Rc::from(contents));
    }

    fn set_dispatcher(&mut self, dispatcher: Box<dyn KernelDispatcher>) {
        self.custom_dispatcher = Some(dispatcher);
    }

    fn set_cell_executor(&mut self, executor: Box<dyn NotebookCellExecutor>) {
        self.custom_executor = Some(executor);
    }

    fn register_source(
        &mut self,
        source: Box<dyn SourceService>,
    ) -> Result<(), NotebookRuntimeError> {
        self.sources.register(source);
        Ok(())
    }

    fn unregister_source(&mut self, id: &str) -> Result<(), NotebookRuntimeError> {
        if self.sources.unregister(id) {
            Ok(())
        } else {
            Err(NotebookRuntimeError::Source(SourceError::NotFound(
                id.to_string(),
            )))
        }
    }

    fn list_sources(&self) -> Result<Vec<EntityMap>, NotebookRuntimeError> {
        Ok(self.sources.list())
    }

    fn set_default_source(&mut self, id: &str) -> Result<(), NotebookRuntimeError> {
        self.sources
            .set_default(id)
            .map_err(NotebookRuntimeError::Source)
    }

    fn register_contents(
        &mut self,
        contents: Box<dyn ContentsService>,
    ) -> Result<(), NotebookRuntimeError> {
        self.contents.register_boxed(contents);
        Ok(())
    }

    fn unregister_contents(&mut self, id: &str) -> Result<(), NotebookRuntimeError> {
        if self.contents.unregister(id) {
            Ok(())
        } else {
            Err(NotebookRuntimeError::Contents(ContentsError::NotFound(
                id.to_string(),
            )))
        }
    }

    fn list_contents(&self) -> Result<Vec<EntityMap>, NotebookRuntimeError> {
        Ok(self.contents.list())
    }

    fn set_default_contents(&mut self, id: &str) -> Result<(), NotebookRuntimeError> {
        self.contents
            .set_default(id)
            .map_err(NotebookRuntimeError::Contents)
    }

    fn register_kernel(&mut self, kernel: Box<dyn Kernel>) -> Result<(), NotebookRuntimeError> {
        self.kernels.register_boxed(kernel);
        Ok(())
    }

    fn unregister_kernel(&mut self, id: &str) -> Result<(), NotebookRuntimeError> {
        if self.kernels.unregister(id) {
            Ok(())
        } else {
            Err(NotebookRuntimeError::Dispatcher(
                crate::domain::KernelDispatcherError::NotFound(id.to_string()),
            ))
        }
    }

    fn list_kernels(&self) -> Result<Vec<EntityMap>, NotebookRuntimeError> {
        Ok(self.kernels.list())
    }

    fn set_default_kernel(&mut self, id: &str) -> Result<(), NotebookRuntimeError> {
        self.kernels
            .set_default(id)
            .map_err(NotebookRuntimeError::Dispatcher)
    }
}
