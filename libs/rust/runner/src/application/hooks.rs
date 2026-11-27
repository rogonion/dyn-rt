//! Hooks — the collapsed post-handler (ADR 0011). They live in the CONTEXT
//! entity under [`CTX_HOOKS`], not in a runner parameter: `Runner::run` takes
//! only the reference. Each hook is a callable-kind CELL
//! (`metadata.dynrt.contract = "fn"`); the runner executes it through the
//! same kernel around the cell's `execute`, passing the result as
//! `metadata.dynrt.args.input`. Reserved keys: `begin` (once before, no
//! input), `output` (once after, input = the result entity), `end` (once
//! after, no input). An empty result from the `output` hook means "keep the
//! original".

use dyn_rt_reflect::Reflect;

use crate::domain::keys::CTX_HOOKS;
use crate::domain::{BoxFuture, CapabilityNotFound, Context, EntityMap, KernelError, box_reflect};

pub use crate::domain::keys::{CTX_HOOKS as HOOKS_KEY, HOOK_BEGIN, HOOK_END, HOOK_OUTPUT};

/// Build the `dynrt:hooks` context entity from optional hook cells
/// (insertion-ordered; absent keys are simply missing).
pub fn hooks_entity(
    begin: Option<EntityMap>,
    output: Option<EntityMap>,
    end: Option<EntityMap>,
) -> EntityMap {
    let mut hooks = EntityMap::new();
    if let Some(hook) = begin {
        hooks.insert(HOOK_BEGIN, box_reflect(hook));
    }
    if let Some(hook) = output {
        hooks.insert(HOOK_OUTPUT, box_reflect(hook));
    }
    if let Some(hook) = end {
        hooks.insert(HOOK_END, box_reflect(hook));
    }
    hooks
}

/// Read hook cell `key` from a hooks entity (cloned).
pub fn hook_cell(hooks: &EntityMap, key: &str) -> Option<EntityMap> {
    hooks
        .get(key)
        .and_then(|value| value.reflect_as_any().downcast_ref::<EntityMap>())
        .cloned()
}

/// Fetch the hooks entity from a context. A [`CapabilityNotFound`] miss means
/// "no hooks"; any other lookup failure propagates.
pub fn hooks_from<'a>(
    ctx: &'a dyn Context,
) -> BoxFuture<'a, Result<Option<EntityMap>, KernelError>> {
    Box::pin(async move {
        match ctx.get(CTX_HOOKS, None).await {
            Ok(value) => Ok(value.reflect_as_any().downcast_ref::<EntityMap>().cloned()),
            Err(err) if is_capability_not_found(&err) => Ok(None),
            Err(err) => Err(err),
        }
    })
}

/// Whether `err` is the standard capability-miss adapter error.
pub fn is_capability_not_found(err: &KernelError) -> bool {
    matches!(err, KernelError::Adapter(inner) if inner.downcast_ref::<CapabilityNotFound>().is_some())
}
