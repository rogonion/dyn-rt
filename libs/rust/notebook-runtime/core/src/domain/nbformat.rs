//! Well-known key names for the nbformat/dyn-rt boundary (ADR 0011).
//! Entities are open maps, but at the file boundary (and for cross-language
//! conformance) these string keys are the contract. Std-only.

use dyn_rt_reflect::Reflect;

use dyn_rt_reflect::{EntityMap, box_reflect};

/// Cell reference entity: `{ "notebook": "…​.ipynb", "cell": "id" | index }`.
pub const REF_NOTEBOOK: &str = "notebook";
pub const REF_CELL: &str = "cell";

/// Resolved-cell entity keys (normalized nbformat cell fields).
pub const CELL_TYPE: &str = "cell_type";
pub const CELL_ID: &str = "id";
pub const CELL_SOURCE: &str = "source";
pub const CELL_METADATA: &str = "metadata";
pub const CELL_OUTPUTS: &str = "outputs";
pub const CELL_EXECUTION_COUNT: &str = "execution_count";

/// The `metadata.dynrt` namespace for dyn-rt configuration.
pub const DYNRT_METADATA: &str = "dynrt";

/// `metadata.dynrt.contract`: the execution-kind selector (`"fn"` ⇒ callable,
/// anything else ⇒ script). See [`crate::domain::run::ExecutionKind`].
pub const DYNRT_CONTRACT: &str = "contract";

/// `metadata.dynrt.fn`: the callable slug for same-program execution.
pub const DYNRT_FN: &str = "fn";

/// `metadata.dynrt.args`: the call arguments entity.
pub const DYNRT_ARGS: &str = "args";

/// `metadata.dynrt.hook`: set by the adapter driving hooks on the hook cells it executes, so
/// kernels can tell hook executions apart from real cell executions (lineage).
pub const DYNRT_HOOK: &str = "hook";

/// `metadata.dynrt.kernel`: the kernel `id()` that will execute this cell.
/// A caller may set it as a routing HINT (polyglot dispatchers route on it);
/// `KernelDispatcher::prepare` overwrites it with the RESOLVED kernel id —
/// `Ok` from `prepare` means a kernel was found, and `execute` reads the
/// resolution from here instead of looking the kernel up again.
pub const DYNRT_KERNEL: &str = "kernel";

/// `metadata.dynrt.handler`: an INLINE callable handler payload (an
/// `InlineHandler` — the reference carried the function itself, not a slug).
/// In-program only; never JSON-representable, so it cannot cross the wire.
/// The fn source also resolves slug references into this pointer (ADR 0011
/// amendment 15), so kernels only execute what the cell carries.
pub const DYNRT_HANDLER: &str = "handler";

/// `metadata.dynrt.required_args`: string array of arg keys the callable cell
/// requires (stamped by the source from the fn registry entry); checked by
/// the kernel at `execute` time, AFTER `run_with_args` merged the args.
pub const DYNRT_REQUIRED_ARGS: &str = "required_args";

/// `metadata.dynrt.source`: the resolved source `id()` that produced this cell.
pub const DYNRT_SOURCE: &str = "source";

/// `metadata.dynrt.sources` / `metadata.dynrt.kernels`: the routing HINT
/// arrays copied from the reference (`sources`/`kernels` props), so the
/// hints track into the cell all the way to `execute`.
pub const DYNRT_SOURCES: &str = "sources";
pub const DYNRT_KERNELS: &str = "kernels";

/// `metadata.dynrt.content`: the resolved contents-service `id()` that served
/// this cell.
pub const DYNRT_CONTENT: &str = "content";

/// `metadata.dynrt.contents`: the contents-service routing HINT array copied
/// from the reference (`contents` prop), tracked into the cell.
pub const DYNRT_CONTENTS: &str = "contents";

/// The resolved contents-service id of a cell: `metadata.dynrt.content`, when
/// present.
pub fn content_id_of(cell: &EntityMap) -> Option<&str> {
    cell.get(CELL_METADATA)
        .and_then(|metadata| metadata.reflect_as_any().downcast_ref::<EntityMap>())
        .and_then(|metadata| metadata.get(DYNRT_METADATA))
        .and_then(|dynrt| dynrt.reflect_as_any().downcast_ref::<EntityMap>())
        .and_then(|dynrt| dynrt.get_str(DYNRT_CONTENT))
}

/// The resolved (or hinted) kernel id of a cell: `metadata.dynrt.kernel` as a
/// string, when present.
pub fn kernel_id_of(cell: &EntityMap) -> Option<&str> {
    cell.get(CELL_METADATA)
        .and_then(|metadata| metadata.reflect_as_any().downcast_ref::<EntityMap>())
        .and_then(|metadata| metadata.get(DYNRT_METADATA))
        .and_then(|dynrt| dynrt.reflect_as_any().downcast_ref::<EntityMap>())
        .and_then(|dynrt| dynrt.get_str(DYNRT_KERNEL))
}

/// Reserved mime key in an output's `data` bundle that carries a directive
/// (`{kind:"invoke", notebook, cell, args, strategy}`).
pub const DIRECTIVE_MIME: &str = "application/vnd.dynrt.directive+json";

/// Set `metadata.dynrt.<key> = value` on `cell` (the nested maps are created
/// as needed). Used by NotebookRuntime (`run_with_args`) and by adapters marking
/// hook cells.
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

/// `metadata.dynrt.mode`: the expected execution mode of a cell —
/// `"execute"` (single result) or `"events"` (stream outputs through an
/// `EventSink`). Absent means `execute`.
pub const DYNRT_MODE: &str = "mode";
/// Mode value: plain execute, single result entity.
pub const MODE_EXECUTE: &str = "execute";
/// Mode value: streaming execution (`execute_events` with a sink).
pub const MODE_EVENTS: &str = "events";

/// `metadata.dynrt.tags` — tag hints copied from the reference.
pub const DYNRT_TAGS: &str = "tags";
/// `metadata.dynrt.capabilities` — capability hints copied from the reference.
pub const DYNRT_CAPABILITIES: &str = "capabilities";
/// `metadata.dynrt.language` — language hint copied from the reference.
pub const DYNRT_LANGUAGE: &str = "language";

/// The execution mode hinted by a cell: `metadata.dynrt.mode` as a string,
/// when present.
pub fn mode_of(cell: &EntityMap) -> Option<&str> {
    cell.get(CELL_METADATA)
        .and_then(|metadata| metadata.reflect_as_any().downcast_ref::<EntityMap>())
        .and_then(|metadata| metadata.get(DYNRT_METADATA))
        .and_then(|dynrt| dynrt.reflect_as_any().downcast_ref::<EntityMap>())
        .and_then(|dynrt| dynrt.get_str(DYNRT_MODE))
}
