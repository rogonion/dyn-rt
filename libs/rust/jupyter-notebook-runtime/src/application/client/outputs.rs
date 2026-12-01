//! Client-side save-back (ADR 0018): in the vanilla flow the CLIENT merges the
//! executed cell's outputs into the notebook document and saves it via the
//! contents API — the kernel never writes the notebook. This is the pure
//! document merge; the transport is `ContentsClient::save`.

use dyn_rt_reflect::{EntityMap, Reflect, ReflectRef, box_reflect};

use crate::domain::wire::{CELL_EXECUTION_COUNT, CELL_ID, CELL_OUTPUTS, NB_CELLS};

/// Merge `outputs` and `execution_count` into the cell `cell_id` of a notebook
/// document entity, returning the updated document (the input is not mutated).
/// Cells are matched by their `id`; an unknown cell id returns the document
/// unchanged. Storage-agnostic: walks the `cells` sequence through the
/// `ReflectSequence` interface and rebuilds it with the patched cell.
pub fn apply_execution_outputs(
    doc: &EntityMap,
    cell_id: &str,
    outputs: Vec<EntityMap>,
    execution_count: i64,
) -> EntityMap {
    let mut doc = doc.clone();
    let Some(cells_value) = doc.get(NB_CELLS) else {
        return doc;
    };
    let ReflectRef::Sequence(seq) = cells_value.reflect_ref() else {
        return doc;
    };
    let mut rebuilt: Vec<Box<dyn Reflect>> = Vec::new();
    for cell in seq.reflect_iter() {
        if let Some(cell_map) = cell.reflect_as_any().downcast_ref::<EntityMap>() {
            if cell_map.get_str(CELL_ID) == Some(cell_id) {
                let mut patched = cell_map.clone();
                patched.insert(CELL_OUTPUTS, box_reflect(outputs.clone()));
                patched.insert(CELL_EXECUTION_COUNT, box_reflect(execution_count));
                rebuilt.push(box_reflect(patched));
                continue;
            }
        }
        rebuilt.push(cell.reflect_clone());
    }
    doc.insert(NB_CELLS, box_reflect(rebuilt));
    doc
}
