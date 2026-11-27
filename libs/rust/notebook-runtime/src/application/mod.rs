//! Application layer: the `NotebookRuntime` — the reference dispatcher — and the
//! reusable `execute_cell` (ADR 0011).
//!
//! The NotebookRuntime is a pure middleman over the two ports and knows NOTHING but
//! `prepare` + `execute`: `locate → dispatcher.prepare(cell) →
//! dispatcher.execute(prepared.cell, prepared.context)`. No hooks (adapters drive
//! `dynrt:hooks` themselves), no run info (the kernel's prepared context
//! carries `dynrt:cell`/`dynrt:run`), no loop policy, no tracking — DAG
//! continuation, budgets and lineage are kernel-adapter policy underneath the
//! single `execute` call, reusing [`execute_cell`] for each next cell.

use crate::domain::nbformat::DYNRT_ARGS;
use crate::domain::{
    EntityMap, KernelDispatcher, Locator, NotebookRuntimeError, PreparedCell, box_reflect,
    set_dynrt,
};

/// The NotebookRuntime: two ports, one method. Executing a single cell is the whole
/// motive — whether that cell is the entry cell of a notebook ("play all"
/// loops `run` over references) or the first cell of a job-system DAG (the
/// kernel adapter drives the rest underneath) is the caller's/adapter's
/// context, not the runtime's.
pub struct NotebookRuntime<L: Locator, D: KernelDispatcher> {
    pub locator: L,
    pub dispatcher: D,
}

impl<L: Locator, D: KernelDispatcher> NotebookRuntime<L, D> {
    pub fn new(locator: L, dispatcher: D) -> Self {
        NotebookRuntime {
            locator,
            dispatcher,
        }
    }

    /// The one-method composition: locate the cell, then execute exactly
    /// that one cell.
    pub async fn run(&self, reference: &EntityMap) -> Result<EntityMap, NotebookRuntimeError> {
        let cell = self.locator.locate(reference).await?;
        execute_cell(&self.dispatcher, &cell).await
    }

    /// The cheap resolution check: locate the cell and run ONLY the
    /// dispatcher's `prepare` — never `execute`. `Ok` means a kernel was
    /// found for the cell and the returned [`PreparedCell`] carries the
    /// resolved kernel id at `metadata.dynrt.kernel` plus the context the
    /// cell would run in — e.g. a notebook UI can show "executable" state
    /// without running anything. `Err(NotebookRuntimeError::Dispatcher(
    /// KernelDispatcherError::NotFound(..)))` means no kernel serves this cell.
    pub async fn prepare(
        &self,
        reference: &EntityMap,
    ) -> Result<PreparedCell, NotebookRuntimeError> {
        let cell = self.locator.locate(reference).await?;
        Ok(self.dispatcher.prepare(&cell).await?)
    }

    /// `run` with `args` embedded at `cell.metadata.dynrt.args` (the located
    /// cell is cloned; the source is untouched).
    pub async fn run_with_args(
        &self,
        reference: &EntityMap,
        args: &EntityMap,
    ) -> Result<EntityMap, NotebookRuntimeError> {
        let cell = self.locator.locate(reference).await?;
        let cell = with_args(&cell, args);
        execute_cell(&self.dispatcher, &cell).await
    }
}

/// Clone `cell` and set `metadata.dynrt.args = args`.
pub fn with_args(cell: &EntityMap, args: &EntityMap) -> EntityMap {
    let mut out = cell.clone();
    set_dynrt(&mut out, DYNRT_ARGS, box_reflect(args.clone()));
    out
}

/// Execute ONE cell: `dispatcher.prepare(cell)` → `dispatcher.execute` with
/// the prepared cell and its prepared context. Public so dispatcher adapters
/// driving a DAG underneath a single `NotebookRuntime::run` call reuse the
/// exact same per-cell pipeline for each next cell (and drive their own
/// hooks around it).
pub async fn execute_cell<D: KernelDispatcher>(
    dispatcher: &D,
    cell: &EntityMap,
) -> Result<EntityMap, NotebookRuntimeError> {
    let prepared = dispatcher.prepare(cell).await?;
    Ok(dispatcher
        .execute(&prepared.cell, prepared.context.as_ref())
        .await?)
}
