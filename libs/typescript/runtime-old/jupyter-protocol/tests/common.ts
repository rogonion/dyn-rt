// Shared helpers for the jupyter-protocol test suites (ADR 0009), port of
// libs/rust/runtime/jupyter-protocol/tests/common/mod.rs: fixture loaders
// reading the shared `libs/testdata/nbformat/` (ADR 0004 tier 2, shared with
// the Rust port), cell/notebook builders, and a full execute_request content.
//
// TS adaptation: the Rust `entity_map!` / `JsonSeq` / `box_reflect` builders
// collapse to plain object/array literals — a plain object IS the EntityMap
// and an array IS the JsonSeq. Rust's unit scalar `()` (JSON null) is `null`.

import { readTestdata, readTestdataJson } from "@dyn-rt/test-support";
import { Notebook, nb } from "../src/index.ts";
import type { EntityMap } from "../src/index.ts";

/** Reads a shared fixture from `libs/testdata/nbformat/` byte-identically. */
export function testdata(name: string): string {
  return readTestdata("nbformat", name);
}

/** Reads a shared `.ipynb` fixture from `libs/testdata/nbformat/` as JSON. */
export function testdataJson(name: string): unknown {
  return readTestdataJson("nbformat", name);
}

/** A minimal valid code cell map. */
export function codeCell(id: string, source: string): EntityMap {
  return {
    [nb.CELL_ID]: id,
    [nb.CELL_TYPE]: nb.CODE,
    [nb.SOURCE]: source,
    [nb.METADATA]: {},
    [nb.OUTPUTS]: [],
    [nb.EXECUTION_COUNT]: null, // Rust unit scalar `()` crosses as JSON null
  };
}

/** A minimal valid markdown cell map. */
export function markdownCell(id: string, source: string): EntityMap {
  return {
    [nb.CELL_ID]: id,
    [nb.CELL_TYPE]: nb.MARKDOWN,
    [nb.SOURCE]: source,
    [nb.METADATA]: {},
  };
}

/** A small valid notebook: one markdown cell + one code cell. */
export function sampleNotebook(): Notebook {
  return Notebook.fromMap({
    [nb.CELLS]: [markdownCell("md-1", "# Title\n"), codeCell("code-1", "hello\n")],
    [nb.METADATA]: {
      kernelspec: {
        name: "dynrt",
        language: "markdown",
        display_name: "dyn-rt",
      },
    },
    [nb.NBFORMAT]: 4,
    [nb.NBFORMAT_MINOR]: 5,
  });
}

/** An `execute_request` content map with every field set. */
export function fullExecuteContent(): EntityMap {
  return {
    code: "# run\n",
    cell_id: "code-1",
    silent: false,
    store_history: true,
    allow_stdin: false,
    stop_on_error: true,
    user_expressions: { x: 1 },
  };
}
