//! Hook helpers for kernel adapters (ADR 0011) — the runtime itself has no
//! concept of hooks. Hooks live in the context entity under
//! [`CTX_HOOKS`](crate::adapters::kernel::keys::CTX_HOOKS); each hook is a
//! callable-kind CELL that the adapter executes through its own dispatcher around
//! `execute` — [`hook_cell_with_input`] marks the cell (`metadata.dynrt.hook`)
//! and passes the current output as `metadata.dynrt.args.input`. Reserved
//! keys: `begin` (once before, no input), `output` (with input = the result;
//! an empty returned entity means "keep the original"), `end` (once after).

use dyn_rt_reflect::Reflect;

use crate::adapters::kernel::keys::CTX_HOOKS;
use crate::domain::wire::{DYNRT_ARGS, DYNRT_HOOK};
use crate::domain::{
    CapabilityNotFound, Context, EntityMap, KernelDispatcherError, box_reflect, set_dynrt,
};
use crate::entity_map;

pub use crate::adapters::kernel::keys::{
    CTX_HOOKS as HOOKS_KEY, HOOK_BEGIN, HOOK_END, HOOK_OUTPUT,
};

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
pub async fn hooks_from(ctx: &dyn Context) -> Result<Option<EntityMap>, KernelDispatcherError> {
    match ctx.get(CTX_HOOKS, None).await {
        Ok(value) => Ok(value.reflect_as_any().downcast_ref::<EntityMap>().cloned()),
        Err(err) if is_capability_not_found(&err) => Ok(None),
        Err(err) => Err(err),
    }
}

/// Whether `err` is the standard capability-miss adapter error.
pub fn is_capability_not_found(err: &KernelDispatcherError) -> bool {
    matches!(err, KernelDispatcherError::Adapter(inner) if inner.downcast_ref::<CapabilityNotFound>().is_some())
}

/// Prepare a hook cell for execution: mark it (`metadata.dynrt.hook = key`)
/// so kernels exclude hooks from lineage, and when `input` is given pass it
/// as `metadata.dynrt.args.input`.
pub fn hook_cell_with_input(hook: EntityMap, key: &str, input: Option<&EntityMap>) -> EntityMap {
    let mut hook = hook;
    set_dynrt(&mut hook, DYNRT_HOOK, box_reflect(key.to_string()));
    if let Some(input) = input {
        let args = entity_map! { "input" => input.clone() };
        set_dynrt(&mut hook, DYNRT_ARGS, box_reflect(args));
    }
    hook
}
