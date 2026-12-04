//! The [`NotebookCellExecutor`] PORT (execute exactly ONE cell) — plus its
//! base error enum [`NotebookCellExecutorError`].

use std::fmt;

use async_trait::async_trait;
use dyn_rt_reflect::EntityMap;

use super::dispatcher::{KernelDispatcher, KernelDispatcherError, PreparedCell};

/// Errors from the [`NotebookCellExecutor`] port: executing ONE cell. The
/// mechanical variant is the dispatcher stage the executor delegates to;
/// custom executors box their own failures into `Adapter`.
#[non_exhaustive]
#[derive(Debug)]
pub enum NotebookCellExecutorError {
    /// The underlying dispatcher stage failed (prepare/execute).
    Dispatcher(KernelDispatcherError),
    /// Adapter/custom-executor-defined failure, boxed; downcast via `Error::source()`.
    Adapter(Box<dyn std::error::Error>),
}

impl fmt::Display for NotebookCellExecutorError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            NotebookCellExecutorError::Dispatcher(e) => write!(f, "dispatcher: {e}"),
            NotebookCellExecutorError::Adapter(err) => write!(f, "adapter error: {err}"),
        }
    }
}

impl std::error::Error for NotebookCellExecutorError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            NotebookCellExecutorError::Dispatcher(e) => Some(e),
            NotebookCellExecutorError::Adapter(err) => Some(err.as_ref()),
        }
    }
}

impl From<KernelDispatcherError> for NotebookCellExecutorError {
    fn from(e: KernelDispatcherError) -> Self {
        NotebookCellExecutorError::Dispatcher(e)
    }
}

/// The notebook CELL EXECUTOR port: the thing that executes exactly ONE
/// (already located) cell — `prepare_cell` is the cheap resolution check,
/// `execute_cell` runs the cell (prepare + execute underneath).
///
/// Every [`KernelDispatcher`] is a cell executor (blanket impl below —
/// prepare + execute IS cell execution), but the port is deliberately
/// separate: a runtime provider may return a CUSTOM executor (caching,
/// metering, DAG-driving, …) that is not a dispatcher at all.
#[async_trait(?Send)]
pub trait NotebookCellExecutor {
    /// The cheap executability check: resolve + prepare the cell, no execution.
    async fn prepare_cell(
        &self,
        cell: &EntityMap,
    ) -> Result<PreparedCell, NotebookCellExecutorError>;

    /// Execute exactly one cell.
    async fn execute_cell(&self, cell: &EntityMap) -> Result<EntityMap, NotebookCellExecutorError>;

    /// Execute exactly one cell, streaming outputs as [`super::channel::OutputEvent`]s
    /// into `sink`. Default: `execute_cell` + one `Result` event. Custom
    /// executors that are not dispatchers get the default; the blanket impl
    /// below delegates to the dispatcher's `execute_events` so dispatcher
    /// overrides propagate.
    async fn execute_cell_events(
        &self,
        cell: &EntityMap,
        sink: &dyn super::channel::EventSink,
    ) -> Result<EntityMap, NotebookCellExecutorError> {
        let out = self.execute_cell(cell).await?;
        sink.emit(super::channel::OutputEvent::Result { data: out.clone() });
        Ok(out)
    }
}

/// Every dispatcher is a cell executor: `execute_cell` = `prepare` + `execute`.
#[async_trait(?Send)]
impl<D: KernelDispatcher + ?Sized> NotebookCellExecutor for D {
    async fn prepare_cell(
        &self,
        cell: &EntityMap,
    ) -> Result<PreparedCell, NotebookCellExecutorError> {
        Ok(self.prepare(cell).await?)
    }

    async fn execute_cell(&self, cell: &EntityMap) -> Result<EntityMap, NotebookCellExecutorError> {
        let prepared = self.prepare(cell).await?;
        Ok(self
            .execute(&prepared.cell, prepared.context.as_ref())
            .await?)
    }

    async fn execute_cell_events(
        &self,
        cell: &EntityMap,
        sink: &dyn super::channel::EventSink,
    ) -> Result<EntityMap, NotebookCellExecutorError> {
        let prepared = self.prepare(cell).await?;
        Ok(self
            .execute_events(&prepared.cell, prepared.context.as_ref(), sink)
            .await?)
    }
}
