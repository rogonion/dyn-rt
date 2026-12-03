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
}

impl fmt::Display for NotebookRuntimeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            NotebookRuntimeError::Locator(e) => write!(f, "locator: {e}"),
            NotebookRuntimeError::Dispatcher(e) => write!(f, "dispatcher: {e}"),
            NotebookRuntimeError::CellExecutor(e) => write!(f, "cell executor: {e}"),
        }
    }
}

impl std::error::Error for NotebookRuntimeError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            NotebookRuntimeError::Locator(e) => Some(e),
            NotebookRuntimeError::Dispatcher(e) => Some(e),
            NotebookRuntimeError::CellExecutor(e) => Some(e),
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
}
