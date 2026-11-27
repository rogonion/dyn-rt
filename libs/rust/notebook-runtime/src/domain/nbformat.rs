//! Well-known key names for the nbformat/dyn-rt boundary (ADR 0011).
//! Entities are open maps, but at the file boundary (and for cross-language
//! conformance) these string keys are the contract. Std-only.

use dyn_rt_reflect::Reflect;

use super::entity::{EntityMap, box_reflect};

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

/// `metadata.dynrt.kernel`: routing hint — the kernel `id()` that should
/// execute this cell (used by polyglot registries).
pub const DYNRT_KERNEL: &str = "kernel";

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
