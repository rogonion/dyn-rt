//! The [`NotebookRuntime`] PROVIDER PORT (report/compose): exposes references
//! to the locator, dispatcher, and cell executor, plus its error enum
//! [`NotebookRuntimeError`] (which stage of the one-cell pipeline failed).

use std::fmt;

use async_trait::async_trait;
use dyn_rt_reflect::{EntityMap, box_reflect};

use super::dispatcher::{KernelDispatcher, KernelDispatcherError, PreparedCell};
use super::executor::{NotebookCellExecutor, NotebookCellExecutorError};
use super::locator::{Locator, LocatorError};
use crate::domain::nbformat::{DYNRT_ARGS, set_dynrt};

/// The NotebookRuntime-level error: which stage of the one-cell pipeline failed. (The
/// NotebookRuntime has no hook stage — hooks are adapter-driven — so adapters box
/// [`super::dispatcher::CallbackError`] into [`KernelDispatcherError::Adapter`] instead.)
#[non_exhaustive]
#[derive(Debug)]
pub enum NotebookRuntimeError {
    Locator(LocatorError),
    Dispatcher(KernelDispatcherError),
    CellExecutor(NotebookCellExecutorError),
    /// Adapter-defined failure (incl. the optional registry-like methods'
    /// `NotImplemented` default), boxed; downcast via `Error::source()`.
    Adapter(Box<dyn std::error::Error>),
}

impl fmt::Display for NotebookRuntimeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            NotebookRuntimeError::Locator(e) => write!(f, "locator: {e}"),
            NotebookRuntimeError::Dispatcher(e) => write!(f, "dispatcher: {e}"),
            NotebookRuntimeError::CellExecutor(e) => write!(f, "cell executor: {e}"),
            NotebookRuntimeError::Adapter(err) => write!(f, "adapter error: {err}"),
        }
    }
}

impl std::error::Error for NotebookRuntimeError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            NotebookRuntimeError::Locator(e) => Some(e),
            NotebookRuntimeError::Dispatcher(e) => Some(e),
            NotebookRuntimeError::CellExecutor(e) => Some(e),
            NotebookRuntimeError::Adapter(err) => Some(err.as_ref()),
        }
    }
}

impl From<LocatorError> for NotebookRuntimeError {
    fn from(e: LocatorError) -> Self {
        NotebookRuntimeError::Locator(e)
    }
}

impl From<KernelDispatcherError> for NotebookRuntimeError {
    fn from(e: KernelDispatcherError) -> Self {
        NotebookRuntimeError::Dispatcher(e)
    }
}

impl From<NotebookCellExecutorError> for NotebookRuntimeError {
    fn from(e: NotebookCellExecutorError) -> Self {
        NotebookRuntimeError::CellExecutor(e)
    }
}

/// Clone `cell` and set `metadata.dynrt.args = args`.
pub fn with_args(cell: &EntityMap, args: &EntityMap) -> EntityMap {
    let mut out = cell.clone();
    set_dynrt(&mut out, DYNRT_ARGS, box_reflect(args.clone()));
    out
}

/// The notebook RUNTIME PROVIDER port: an adapter that provides a runtime by
/// exposing references to the three ports — the [`Locator`] (the store), the
/// [`KernelDispatcher`] (the registry/executor backend), and the
/// [`NotebookCellExecutor`] (what actually executes one cell) — plus setters
/// to override any of them. `run`/`prepare` are convenience defaults over
/// `locator` + `cell_executor`; a provider may override them too (e.g. a
/// DAG-driving runtime).
#[async_trait(?Send)]
pub trait NotebookRuntime {
    /// Stable identity slug of this runtime provider. Default: the type name.
    fn id(&self) -> &str {
        std::any::type_name::<Self>()
    }

    fn locator(&self) -> &dyn Locator;
    fn dispatcher(&self) -> &dyn KernelDispatcher;
    fn cell_executor(&self) -> &dyn NotebookCellExecutor;

    fn set_locator(&mut self, locator: Box<dyn Locator>);
    fn set_dispatcher(&mut self, dispatcher: Box<dyn KernelDispatcher>);
    fn set_cell_executor(&mut self, executor: Box<dyn NotebookCellExecutor>);

    /// The one-call composition: locate the cell, then execute exactly that
    /// one cell.
    async fn run(&self, reference: &EntityMap) -> Result<EntityMap, NotebookRuntimeError> {
        let cell = self.locator().locate(reference).await?;
        Ok(self.cell_executor().execute_cell(&cell).await?)
    }

    /// The cheap resolution check: locate + `prepare_cell` only, never execute.
    async fn prepare(&self, reference: &EntityMap) -> Result<PreparedCell, NotebookRuntimeError> {
        let cell = self.locator().locate(reference).await?;
        Ok(self.cell_executor().prepare_cell(&cell).await?)
    }

    /// `run` with `args` embedded at `cell.metadata.dynrt.args`.
    async fn run_with_args(
        &self,
        reference: &EntityMap,
        args: &EntityMap,
    ) -> Result<EntityMap, NotebookRuntimeError> {
        let cell = self.locator().locate(reference).await?;
        let cell = with_args(&cell, args);
        Ok(self.cell_executor().execute_cell(&cell).await?)
    }

    /// `run` with streaming: locate the cell, then execute it with outputs
    /// streamed as [`super::channel::OutputEvent`]s into `sink`. Default:
    /// `locate` + `execute_cell_events`.
    async fn run_events(
        &self,
        reference: &EntityMap,
        sink: &dyn super::channel::EventSink,
    ) -> Result<EntityMap, NotebookRuntimeError> {
        let cell = self.locator().locate(reference).await?;
        Ok(self
            .cell_executor()
            .execute_cell_events(&cell, sink)
            .await?)
    }

    /// `run_with_args` with streaming: `locate` + embed args + `execute_cell_events`.
    async fn run_with_args_events(
        &self,
        reference: &EntityMap,
        args: &EntityMap,
        sink: &dyn super::channel::EventSink,
    ) -> Result<EntityMap, NotebookRuntimeError> {
        let cell = self.locator().locate(reference).await?;
        let cell = with_args(&cell, args);
        Ok(self
            .cell_executor()
            .execute_cell_events(&cell, sink)
            .await?)
    }

    /// `run` dispatching on the CELL's execution-mode hint
    /// (`metadata.dynrt.mode`, see `crate::domain::nbformat::mode_of`):
    /// `"events"` + a sink → stream via `execute_cell_events`; anything else →
    /// plain `execute_cell`. With `args` embedded at `metadata.dynrt.args`.
    async fn run_mode(
        &self,
        reference: &EntityMap,
        args: Option<&EntityMap>,
        sink: Option<&dyn super::channel::EventSink>,
    ) -> Result<EntityMap, NotebookRuntimeError> {
        let cell = self.locator().locate(reference).await?;
        let cell = match args {
            Some(args) => with_args(&cell, args),
            None => cell,
        };
        let mode = crate::domain::nbformat::mode_of(&cell)
            .unwrap_or(crate::domain::nbformat::MODE_EXECUTE);
        match (mode, sink) {
            (crate::domain::nbformat::MODE_EVENTS, Some(sink)) => Ok(self
                .cell_executor()
                .execute_cell_events(&cell, sink)
                .await?),
            _ => Ok(self.cell_executor().execute_cell(&cell).await?),
        }
    }

    // -- registry-like methods (ADR 0011 amendment 11) ---------------------------
    //
    // OPTIONAL: the default body is a `NotImplemented` adapter error, so a
    // plain single-locator/single-kernel runtime stays valid, while a
    // registry runtime (the default `ComposedNotebookRuntime`) overrides them.
    // Standardization means consumers (jsonpath-notebook, hosts) can always TRY
    // to add a locator/kernel and get a uniform error when the runtime is not
    // a registry — and can swap in a fully custom runtime (e.g. multi-threaded).

    /// Register a locator under its `id()`. Default: `NotImplemented`.
    fn register_locator(&mut self, _locator: Box<dyn Locator>) -> Result<(), NotebookRuntimeError> {
        Err(not_implemented("register_locator"))
    }

    /// Remove the locator registered under `id`. Default: `NotImplemented`.
    fn unregister_locator(&mut self, _id: &str) -> Result<(), NotebookRuntimeError> {
        Err(not_implemented("unregister_locator"))
    }

    /// Descriptors of all registered locators (registration order). Default:
    /// `NotImplemented`.
    fn list_locators(&self) -> Result<Vec<EntityMap>, NotebookRuntimeError> {
        Err(not_implemented("list_locators"))
    }

    /// Set the default locator (used when no hint matches). Default:
    /// `NotImplemented`.
    fn set_default_locator(&mut self, _id: &str) -> Result<(), NotebookRuntimeError> {
        Err(not_implemented("set_default_locator"))
    }

    /// Register a kernel (dispatcher) under its `id()`. Default: `NotImplemented`.
    fn register_kernel(
        &mut self,
        _kernel: Box<dyn KernelDispatcher>,
    ) -> Result<(), NotebookRuntimeError> {
        Err(not_implemented("register_kernel"))
    }

    /// Remove the kernel registered under `id`. Default: `NotImplemented`.
    fn unregister_kernel(&mut self, _id: &str) -> Result<(), NotebookRuntimeError> {
        Err(not_implemented("unregister_kernel"))
    }

    /// Descriptors of all registered kernels (registration order). Default:
    /// `NotImplemented`.
    fn list_kernels(&self) -> Result<Vec<EntityMap>, NotebookRuntimeError> {
        Err(not_implemented("list_kernels"))
    }

    /// Set the default kernel. Default: `NotImplemented`.
    fn set_default_kernel(&mut self, _id: &str) -> Result<(), NotebookRuntimeError> {
        Err(not_implemented("set_default_kernel"))
    }
}

/// The uniform "optional port method" error.
fn not_implemented(op: &str) -> NotebookRuntimeError {
    NotebookRuntimeError::Adapter(Box::new(super::super::error::NotImplemented(
        op.to_string(),
    )))
}
