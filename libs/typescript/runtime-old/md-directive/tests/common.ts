// Shared helpers for the md-directive test suites (ADR 0009), port of
// libs/rust/runtime/md-directive/tests/common/mod.rs: fixture loaders reading
// the shared `libs/testdata/md-directive/` (ADR 0004 tier 2, shared with the
// Rust port).

import { readTestdataJson } from "@dyn-rt/test-support";
import { uriToUriString } from "@dyn-rt/uri";
import type { Directive } from "../src/index.ts";

interface NotebookCell {
  cell_type: string;
  id?: string;
  source: string | string[];
}

/**
 * Loads an `.ipynb` fixture from `libs/testdata/md-directive/` and returns its
 * first code cell as `[cellId, source]` — `source` joins the nbformat
 * line-array form (or is the plain string form).
 */
export function codeCellOf(fixtureName: string): [string, string] {
  const notebook = readTestdataJson("md-directive", fixtureName) as { cells: NotebookCell[] };
  for (const cell of notebook.cells) {
    if (cell.cell_type !== "code") {
      continue;
    }
    const id = cell.id ?? "";
    const source = Array.isArray(cell.source) ? cell.source.join("") : cell.source;
    return [id, source];
  }
  throw new Error(`fixture ${fixtureName} has no code cell`);
}

/** Renders a directive as `format|uri|body?` for assertions (newlines escaped). */
export function renderDirective(d: Directive): string {
  return `${d.format}|${uriToUriString(d.uri)}|${(d.body ?? "<none>").replace(/\n/g, "\\n")}`;
}
