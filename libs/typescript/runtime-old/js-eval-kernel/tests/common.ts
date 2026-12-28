// Shared helpers for the js-eval-kernel test suites (ADR 0009): fixture
// loaders reading the shared `libs/testdata/js-eval-kernel/` (ADR 0004 tier 2
// — TS-only consumers: Rust has no eval kernel), cell builders, message
// readers, and the execute_request helper.

import { readTestdata, readTestdataJson } from "@dyn-rt/test-support";
import type { Message } from "@dyn-rt/jupyter-protocol";
import { executeRequest } from "@dyn-rt/jupyter-protocol";
import { asMap, scalarString } from "@dyn-rt/reflect";

import type { JsEvalKernelError } from "../src/error.ts";

// ---------------------------------------------------------------------------
// fixtures
// ---------------------------------------------------------------------------

// NOTE: the fixtures under libs/testdata/js-eval-kernel/ are TS-only
// consumers — Rust has no eval kernel (eval is a JS/TS-runtime concept).

/** Reads a shared js-eval-kernel fixture from `libs/testdata/js-eval-kernel/` (ADR 0004 tier 2). */
export function jsEvalKernelFixture(name: string): string {
  return readTestdata("js-eval-kernel", name);
}

interface NotebookCell {
  cell_type: string;
  id?: string;
  source: string | string[];
}

/**
 * Loads an `.ipynb` fixture from `libs/testdata/js-eval-kernel/` and returns
 * its first code cell as `[cellId, source]` — `source` joins the nbformat
 * line-array form (or is the plain string form).
 */
export function codeCellOf(fixture: string): [string, string] {
  const first = codeCellsOf(fixture)[0];
  if (first === undefined) {
    throw new Error(`fixture ${fixture} has no code cell`);
  }
  return first;
}

/**
 * Loads an `.ipynb` fixture and returns ALL its code cells as
 * `[cellId, source][]` (source joins the nbformat line-array form).
 */
export function codeCellsOf(fixture: string): [string, string][] {
  const notebook = readTestdataJson("js-eval-kernel", fixture) as { cells: NotebookCell[] };
  const out: [string, string][] = [];
  for (const cell of notebook.cells) {
    if (cell.cell_type !== "code") {
      continue;
    }
    const id = cell.id ?? "";
    const source = Array.isArray(cell.source) ? cell.source.join("") : cell.source;
    out.push([id, source]);
  }
  return out;
}

// ---------------------------------------------------------------------------
// cell builders
// ---------------------------------------------------------------------------

/** Builds a code cell with one run directive (fence format `format`, default js) carrying `source`. */
export function runCell(source: string, format: string = "js"): string {
  return `\`\`\`${format} dynrt://js-eval/run\n${source}\n\`\`\`\n`;
}

/** Builds a code cell with two run directives. */
export function runCell2(source1: string, source2: string, format: string = "js"): string {
  return `\`\`\`${format} dynrt://js-eval/run\n${source1}\n\`\`\`\n\n\`\`\`${format} dynrt://js-eval/run\n${source2}\n\`\`\`\n`;
}

// ---------------------------------------------------------------------------
// request builders
// ---------------------------------------------------------------------------

/** Builds an `execute_request` Message for `code` (optionally silent). */
export function executeRequestOf(code: string, silent: boolean = false): Message {
  const msg = executeRequest(code, "cell-1", "s1", "tester");
  if (silent) {
    const content = asMap(msg.envelope.content);
    if (content === undefined) throw new Error("content not a map");
    content["silent"] = true;
  }
  return msg;
}

// ---------------------------------------------------------------------------
// message readers
// ---------------------------------------------------------------------------

/** Reads the `text/plain` data of an execute_result broadcast, if present. */
export function resultText(msg: Message): string | undefined {
  const content = asMap(msg.envelope.content);
  if (content === undefined) {
    return undefined;
  }
  const data = asMap(content["data"]);
  if (data === undefined) {
    return undefined;
  }
  return scalarString(data["text/plain"]);
}

/** Reads the `application/json` data of an execute_result broadcast, if present. */
export function resultJson(msg: Message): string | undefined {
  const content = asMap(msg.envelope.content);
  if (content === undefined) {
    return undefined;
  }
  const data = asMap(content["data"]);
  if (data === undefined) {
    return undefined;
  }
  return scalarString(data["application/json"]);
}

/** Reads the `evalue` of an error broadcast, if present. */
export function errorText(msg: Message): string | undefined {
  const content = asMap(msg.envelope.content);
  if (content === undefined) {
    return undefined;
  }
  return scalarString(content["evalue"]);
}

/** Reads the `ename` of an error broadcast, if present. */
export function errorName(msg: Message): string | undefined {
  const content = asMap(msg.envelope.content);
  if (content === undefined) {
    return undefined;
  }
  return scalarString(content["ename"]);
}

/** Reads the `status` of an execute_reply. */
export function replyStatus(msg: Message): string | undefined {
  const content = asMap(msg.envelope.content);
  if (content === undefined) {
    return undefined;
  }
  return scalarString(content["status"]);
}

/** Reads the `execution_count` of an execute_reply / execute_result. */
export function executionCountOf(msg: Message): number | undefined {
  const content = asMap(msg.envelope.content);
  if (content === undefined) {
    return undefined;
  }
  const value = content["execution_count"];
  return typeof value === "number" ? value : undefined;
}

/** Convenience: the JsEvalKernelError kind string for matches (Rust `err_kind`). */
export function errKind(err: JsEvalKernelError): string {
  return err.kind;
}
