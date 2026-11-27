//! Application layer: the `Runner` — the reference dispatcher — plus the
//! reusable `execute_cell` and the context/hook helpers (ADR 0011).
//!
//! The runner is a pure middleman over the two ports: `locate → next_context
//! → execute` for exactly ONE cell, driving the context's hooks (`begin` /
//! `output` / `end`, read from `dynrt:hooks`) around the call. There is no
//! loop policy and no tracking in core — kernel adapters own DAG
//! continuation, budgets and lineage underneath the single `execute` call,
//! reusing [`execute_cell`] for each next cell.

pub mod context;
pub mod hooks;

pub use context::ScopedContext;
pub use hooks::{hook_cell, hooks_entity, hooks_from, is_capability_not_found};

use dyn_rt_reflect::Reflect;

use crate::domain::keys::{HOOK_BEGIN, HOOK_END, HOOK_OUTPUT};
use crate::domain::nbformat::{CELL_METADATA, DYNRT_ARGS, DYNRT_HOOK, DYNRT_METADATA};
use crate::domain::{
    BoxFuture, CallbackError, EntityMap, Kernel, Locator, RunInfo, RunnerError, box_reflect,
};
use crate::entity_map;

/// The runner: two ports, one method. Executing a single cell is the whole
/// motive — whether that cell is the entry cell of a notebook ("play all"
/// loops `run` over references) or the first cell of a job-system DAG (the
/// kernel adapter drives the rest underneath) is the caller's/adapter's
/// context, not the runner's.
pub struct Runner<L: Locator, K: Kernel> {
    pub locator: L,
    pub kernel: K,
}

impl<L: Locator, K: Kernel> Runner<L, K> {
    pub fn new(locator: L, kernel: K) -> Self {
        Runner { locator, kernel }
    }

    /// The one-method composition: locate the cell, then execute exactly
    /// that one cell.
    pub fn run<'a>(
        &'a self,
        reference: &'a EntityMap,
    ) -> BoxFuture<'a, Result<EntityMap, RunnerError>> {
        Box::pin(async move {
            let cell = self.locator.locate(reference).await?;
            execute_cell(&self.kernel, &cell).await
        })
    }

    /// `run` with `args` embedded at `cell.metadata.dynrt.args` (the located
    /// cell is cloned; the source is untouched).
    pub fn run_with_args<'a>(
        &'a self,
        reference: &'a EntityMap,
        args: &'a EntityMap,
    ) -> BoxFuture<'a, Result<EntityMap, RunnerError>> {
        Box::pin(async move {
            let cell = self.locator.locate(reference).await?;
            let cell = with_args(&cell, args);
            execute_cell(&self.kernel, &cell).await
        })
    }
}

/// Clone `cell` and set `metadata.dynrt.args = args` (nested maps created as
/// needed).
pub fn with_args(cell: &EntityMap, args: &EntityMap) -> EntityMap {
    let mut out = cell.clone();
    set_dynrt(&mut out, DYNRT_ARGS, box_reflect(args.clone()));
    out
}

/// Set `metadata.dynrt.<key> = value` on `cell` (nested maps created as needed).
pub fn set_dynrt(cell: &mut EntityMap, key: &str, value: Box<dyn Reflect>) {
    if !cell.contains_key(CELL_METADATA) {
        cell.insert(CELL_METADATA, box_reflect(EntityMap::new()));
    }
    let metadata = cell
        .get_mut(CELL_METADATA)
        .and_then(|value| value.reflect_as_any_mut().downcast_mut::<EntityMap>())
        .expect("metadata slot was just created as an EntityMap");
    if !metadata.contains_key(DYNRT_METADATA) {
        metadata.insert(DYNRT_METADATA, box_reflect(EntityMap::new()));
    }
    let dynrt = metadata
        .get_mut(DYNRT_METADATA)
        .and_then(|value| value.reflect_as_any_mut().downcast_mut::<EntityMap>())
        .expect("dynrt slot was just created as an EntityMap");
    dynrt.insert(key, value);
}

/// Execute ONE cell: `next_context` → scoped context → hooks from
/// `dynrt:hooks` → `begin` → `execute` → `output` → `end`. Public so kernel
/// adapters driving a DAG underneath a single `Runner::run` call reuse the
/// exact same per-cell pipeline for each next cell.
pub fn execute_cell<'a, K: Kernel>(
    kernel: &'a K,
    cell: &'a EntityMap,
) -> BoxFuture<'a, Result<EntityMap, RunnerError>> {
    Box::pin(async move {
        // 1. the kernel constructs the context for this (next) cell
        let kernel_ctx = kernel.next_context(cell).await?;
        let run = RunInfo::new();
        let ctx = ScopedContext {
            inner: kernel_ctx.as_ref(),
            cell,
            run: &run,
        };
        // 2. hooks from the context (a capability miss = no hooks)
        let hooks = hooks_from(&ctx).await?;
        // 3. begin hook (once, no input)
        if let Some(hooks) = &hooks {
            if let Some(hook) = hook_cell(hooks, HOOK_BEGIN) {
                run_hook(kernel, hook, HOOK_BEGIN, None).await?;
            }
        }
        // 4. execute the single cell
        let mut result = kernel.execute(cell).await?;
        // 5. output hook (once, input = the result entity; empty result = keep)
        if let Some(hooks) = &hooks {
            if let Some(hook) = hook_cell(hooks, HOOK_OUTPUT) {
                let transformed = run_hook(kernel, hook, HOOK_OUTPUT, Some(&result)).await?;
                if !transformed.is_empty() {
                    result = transformed;
                }
            }
        }
        // 6. end hook (once, no input)
        if let Some(hooks) = &hooks {
            if let Some(hook) = hook_cell(hooks, HOOK_END) {
                run_hook(kernel, hook, HOOK_END, None).await?;
            }
        }
        Ok(result)
    })
}

/// Execute one hook cell through the kernel. The hook cell is marked
/// (`metadata.dynrt.hook = key`) so kernels can exclude hooks from lineage,
/// and `input` is passed as `metadata.dynrt.args.input`. A hook failure is
/// reported at the callback stage.
fn run_hook<'a, K: Kernel>(
    kernel: &'a K,
    hook: EntityMap,
    key: &'a str,
    input: Option<&'a EntityMap>,
) -> BoxFuture<'a, Result<EntityMap, RunnerError>> {
    Box::pin(async move {
        let mut hook = hook;
        set_dynrt(&mut hook, DYNRT_HOOK, box_reflect(key.to_string()));
        if let Some(input) = input {
            let args = entity_map! { "input" => input.clone() };
            set_dynrt(&mut hook, DYNRT_ARGS, box_reflect(args));
        }
        kernel
            .execute(&hook)
            .await
            .map_err(|err| RunnerError::Callback(CallbackError::Adapter(Box::new(err))))
    })
}
