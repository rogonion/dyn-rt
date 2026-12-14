// jupyter-protocol application, nbformat side, port of
// libs/rust/runtime/jupyter-protocol/src/application/nbformat.rs:
// `validateNotebook` — nbformat v4 structural validation of the pure-JSON
// notebook tree. Error messages are the Rust ones verbatim (the `{other:?}`
// Debug rendering of `Option<i64>` is reproduced as `Some(n)` / `None`).

import { asMap, asSequence, mapContainsKey, scalarString } from "@dyn-rt/reflect";
import { Notebook, nb } from "../domain/nbformat.ts";
import { JupyterProtocolError } from "../error.ts";

// ---------------------------------------------------------------------------
// notebook validation (nbformat v4)
// ---------------------------------------------------------------------------

/**
 * Validates a [`Notebook`] document against nbformat v4: `nbformat == 4`,
 * `nbformat_minor` in 0..=5, `cells` an array of maps whose `cell_type` is
 * code/markdown/raw, every cell carrying an `id` string and a `metadata` key,
 * code cells carrying an `outputs` array. Throws
 * [`JupyterProtocolError.invalidNotebook`] otherwise.
 */
export function validateNotebook(notebook: Notebook): void {
  const nbformat = notebook.nbformat();
  if (nbformat !== 4) {
    throw JupyterProtocolError.invalidNotebook(`"${nb.NBFORMAT}" must be 4, got ${debugOption(nbformat)}`);
  }
  const minor = notebook.nbformatMinor();
  if (minor === undefined || minor < 0 || minor > 5) {
    throw JupyterProtocolError.invalidNotebook(`"${nb.NBFORMAT_MINOR}" must be in 0..=5, got ${debugOption(minor)}`);
  }
  const cellsValue = notebook.map()[nb.CELLS];
  if (!mapContainsKey(notebook.map(), nb.CELLS)) {
    throw JupyterProtocolError.invalidNotebook(`missing "${nb.CELLS}" sequence`);
  }
  const seq = asSequence(cellsValue);
  if (seq === undefined) {
    throw JupyterProtocolError.invalidNotebook(`"${nb.CELLS}" is not a sequence`);
  }
  for (let index = 0; index < seq.length; index++) {
    const item = seq[index];
    const cell = asMap(item);
    if (cell === undefined) {
      throw JupyterProtocolError.invalidNotebook(`cells[${index}] is not a map`);
    }
    const cellType = scalarString(cell[nb.CELL_TYPE]);
    if (cellType === undefined) {
      throw JupyterProtocolError.invalidNotebook(`cells[${index}] is missing "${nb.CELL_TYPE}"`);
    }
    if (cellType !== nb.CODE && cellType !== nb.MARKDOWN && cellType !== nb.RAW) {
      throw JupyterProtocolError.invalidNotebook(`cells[${index}] has unknown cell_type ${JSON.stringify(cellType)}`);
    }
    if (scalarString(cell[nb.CELL_ID]) === undefined) {
      throw JupyterProtocolError.invalidNotebook(`cells[${index}] is missing "${nb.CELL_ID}"`);
    }
    if (!mapContainsKey(cell, nb.METADATA)) {
      throw JupyterProtocolError.invalidNotebook(`cells[${index}] is missing "${nb.METADATA}"`);
    }
    if (cellType === nb.CODE) {
      if (!mapContainsKey(cell, nb.OUTPUTS)) {
        throw JupyterProtocolError.invalidNotebook(`code cells[${index}] is missing "${nb.OUTPUTS}"`);
      }
      if (asSequence(cell[nb.OUTPUTS]) === undefined) {
        throw JupyterProtocolError.invalidNotebook(`code cells[${index}] "${nb.OUTPUTS}" is not a sequence`);
      }
    }
  }
}

/** Rust `{:?}` of `Option<i64>`: `Some(3)` / `None`. */
function debugOption(value: number | undefined): string {
  return value === undefined ? "None" : `Some(${value})`;
}
