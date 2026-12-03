//! The KERNEL seam of schema (mirrors path-notebook's `domain::kernel`): how
//! ONE registry entry executes against the path-notebook executor and how the
//! result entity is interpreted as a validation/conversion outcome. The
//! executor may be remote (frames through a server to a kernel) or local
//! (in-process fn call) — these runners don't care; that is the point of the
//! seam.

use dyn_rt_path::RecursiveDescentSegments;
use dyn_rt_path_notebook::domain::PathNotebookRegistry;
use dyn_rt_reflect::{EntityMap, Reflect, entity_map};

use super::reference::{entry_args, result_value};

/// Is the result entity of a validator entry an explicit invalid?
pub fn is_invalid(result: &EntityMap) -> bool {
    result
        .get("valid")
        .and_then(|v| v.reflect_as_any().downcast_ref::<bool>())
        .copied()
        == Some(false)
}

/// Run ONE validator entry at a concrete `path`: returns the error entity
/// when the entry failed or reported `valid: false`, `None` when valid.
pub async fn run_validator_entry(
    registry: &dyn PathNotebookRegistry,
    path: &RecursiveDescentSegments,
    data: &dyn Reflect,
    reference: &EntityMap,
) -> Option<EntityMap> {
    let args = entry_args(path, data);
    match registry.executor().execute(reference, Some(&args)).await {
        Ok(result) => {
            if is_invalid(&result) {
                Some(result)
            } else {
                None
            }
        }
        Err(err) => Some(entity_map! {
            "error" => err.to_string(),
            "path" => path.to_string(),
        }),
    }
}

/// Run ONE converter entry at a concrete `path`: `Ok(converted value)` on
/// success, `Err(attempt error)` otherwise (the caller aggregates attempts).
pub async fn run_converter_entry(
    registry: &dyn PathNotebookRegistry,
    path: &RecursiveDescentSegments,
    value: &dyn Reflect,
    reference: &EntityMap,
) -> Result<Box<dyn Reflect>, String> {
    let args = entry_args(path, value);
    registry
        .executor()
        .execute(reference, Some(&args))
        .await
        .map(result_value)
        .map_err(|err| err.to_string())
}
