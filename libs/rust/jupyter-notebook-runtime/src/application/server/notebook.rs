//! Server-side cell location (ADR 0018): the server stores the notebook
//! document and locates the cell an `execute_request` refers to (vanilla sends
//! only `code`; our `content.cell_id` extension names the cell in the stored
//! document). The located cell's `metadata` is what the session layer attaches
//! as `ExecutionContext.cell_metadata`.

use dyn_rt_reflect::{EntityMap, ReflectRef};

use crate::domain::wire::{CELL_ID, CELL_METADATA, NB_CELLS};

/// Find the cell with `cell_id` in a notebook document entity (`{cells: [...],
/// metadata: ...}`). Returns the cell entity (cloned), if found.
pub fn cell_by_id(doc: &EntityMap, cell_id: &str) -> Option<EntityMap> {
    let cells = doc.get(NB_CELLS)?;
    if let ReflectRef::Sequence(seq) = cells.reflect_ref() {
        for cell in seq.reflect_iter() {
            if let Some(cell) = cell.reflect_as_any().downcast_ref::<EntityMap>() {
                if cell.get_str(CELL_ID) == Some(cell_id) {
                    return Some(cell.clone());
                }
            }
        }
    }
    None
}

/// The `metadata` entity of a cell entity (empty when absent).
pub fn cell_metadata(cell: &EntityMap) -> EntityMap {
    cell.get(CELL_METADATA)
        .and_then(|m| m.reflect_as_any().downcast_ref::<EntityMap>().cloned())
        .unwrap_or_default()
}
