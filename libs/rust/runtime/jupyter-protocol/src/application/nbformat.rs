//! jupyter-protocol application, nbformat side: [`validate_notebook`] — nbformat
//! v4 structural validation of the pure-JSON notebook tree.

use dyn_rt_reflect::EntityMap;

use crate::domain::{Notebook, nb};
use crate::error::JupyterProtocolError;

// ---------------------------------------------------------------------------
// notebook validation (nbformat v4)
// ---------------------------------------------------------------------------

/// Validates a [`Notebook`] document against nbformat v4: `nbformat == 4`,
/// `nbformat_minor` in 0..=5, `cells` a sequence of maps whose `cell_type` is
/// code/markdown/raw, code cells carrying `outputs` + `metadata`, every cell
/// carrying an `id` string and a `metadata` map.
pub fn validate_notebook(notebook: &Notebook) -> Result<(), JupyterProtocolError> {
    let invalid = |message: String| JupyterProtocolError::InvalidNotebook { message };
    match notebook.nbformat() {
        Some(4) => {}
        other => {
            return Err(invalid(format!(
                "\"{}\" must be 4, got {other:?}",
                nb::NBFORMAT
            )));
        }
    }
    match notebook.nbformat_minor() {
        Some(minor) if (0..=5).contains(&minor) => {}
        other => {
            return Err(invalid(format!(
                "\"{}\" must be in 0..=5, got {other:?}",
                nb::NBFORMAT_MINOR
            )));
        }
    }
    let cells_value = notebook
        .map()
        .get(nb::CELLS)
        .ok_or_else(|| invalid(format!("missing \"{}\" sequence", nb::CELLS)))?;
    let seq = dyn_rt_reflect::as_sequence(cells_value)
        .ok_or_else(|| invalid(format!("\"{}\" is not a sequence", nb::CELLS)))?;
    for (index, item) in seq.reflect_iter().enumerate() {
        let cell = item
            .reflect_as_any()
            .downcast_ref::<EntityMap>()
            .ok_or_else(|| invalid(format!("cells[{index}] is not a map")))?;
        let cell_type = cell
            .get_str(nb::CELL_TYPE)
            .ok_or_else(|| invalid(format!("cells[{index}] is missing \"{}\"", nb::CELL_TYPE)))?;
        if cell_type != nb::CODE && cell_type != nb::MARKDOWN && cell_type != nb::RAW {
            return Err(invalid(format!(
                "cells[{index}] has unknown cell_type {cell_type:?}"
            )));
        }
        if cell.get_str(nb::CELL_ID).is_none() {
            return Err(invalid(format!(
                "cells[{index}] is missing \"{}\"",
                nb::CELL_ID
            )));
        }
        if cell.get(nb::METADATA).is_none() {
            return Err(invalid(format!(
                "cells[{index}] is missing \"{}\"",
                nb::METADATA
            )));
        }
        if cell_type == nb::CODE {
            match cell.get(nb::OUTPUTS) {
                None => {
                    return Err(invalid(format!(
                        "code cells[{index}] is missing \"{}\"",
                        nb::OUTPUTS
                    )));
                }
                Some(value) if dyn_rt_reflect::as_sequence(value).is_none() => {
                    return Err(invalid(format!(
                        "code cells[{index}] \"{}\" is not a sequence",
                        nb::OUTPUTS
                    )));
                }
                Some(_) => {}
            }
        }
    }
    Ok(())
}
