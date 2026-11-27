//! Application layer: the `NotebookRuntime` — the reference dispatcher — and the
//! reusable `execute_cell` (ADR 0011).
//!
//! The runner is a pure middleman over the two ports and knows NOTHING but
//! `prepare` + `execute`: `locate → kernel.prepare(cell) →
//! kernel.execute(prepared.cell, prepared.context)`. No hooks (adapters drive
//! `dynrt:hooks` themselves), no run info (the kernel's prepared context
//! carries `dynrt:cell`/`dynrt:run`), no loop policy, no tracking — DAG
//! continuation, budgets and lineage are kernel-adapter policy underneath the
//! single `execute` call, reusing [`execute_cell`] for each next cell.

use crate::domain::nbformat::DYNRT_ARGS;
use crate::domain::{EntityMap, Kernel, Locator, RunnerError, box_reflect, set_dynrt};

/// The runner: two ports, one method. Executing a single cell is the whole
/// motive — whether that cell is the entry cell of a notebook ("play all"
/// loops `run` over references) or the first cell of a job-system DAG (the
/// kernel adapter drives the rest underneath) is the caller's/adapter's
/// context, not the runtime's.
pub struct NotebookRuntime<L: Locator, K: Kernel> {
    pub locator: L,
    pub kernel: K,
}

impl<L: Locator, K: Kernel> NotebookRuntime<L, K> {
    pub fn new(locator: L, kernel: K) -> Self {
        NotebookRuntime { locator, kernel }
    }

    /// The one-method composition: locate the cell, then execute exactly
    /// that one cell.
    pub async fn run(&self, reference: &EntityMap) -> Result<EntityMap, RunnerError> {
        let cell = self.locator.locate(reference).await?;
        execute_cell(&self.kernel, &cell).await
    }

    /// `run` with `args` embedded at `cell.metadata.dynrt.args` (the located
    /// cell is cloned; the source is untouched).
    pub async fn run_with_args(
        &self,
        reference: &EntityMap,
        args: &EntityMap,
    ) -> Result<EntityMap, RunnerError> {
        let cell = self.locator.locate(reference).await?;
        let cell = with_args(&cell, args);
        execute_cell(&self.kernel, &cell).await
    }
}

/// Clone `cell` and set `metadata.dynrt.args = args`.
pub fn with_args(cell: &EntityMap, args: &EntityMap) -> EntityMap {
    let mut out = cell.clone();
    set_dynrt(&mut out, DYNRT_ARGS, box_reflect(args.clone()));
    out
}

/// Execute ONE cell: `kernel.prepare(cell)` → `kernel.execute` with the
/// prepared cell and its prepared context. Public so kernel adapters driving
/// a DAG underneath a single `NotebookRuntime::run` call reuse the exact same per-cell
/// pipeline for each next cell (and drive their own hooks around it).
pub async fn execute_cell<K: Kernel>(
    kernel: &K,
    cell: &EntityMap,
) -> Result<EntityMap, RunnerError> {
    let prepared = kernel.prepare(cell).await?;
    Ok(kernel
        .execute(&prepared.cell, prepared.context.as_ref())
        .await?)
}
