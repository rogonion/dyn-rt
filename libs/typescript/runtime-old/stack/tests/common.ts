// Shared helpers for the dyn-rt-stack test suites (ADR 0009), port of
// libs/rust/runtime/stack/tests/common/mod.rs: shared .ipynb fixture loading
// (libs/testdata, tier 2), an fn registry with add/double, a lookup cell
// builder, and message-content readers.

import { readTestdata, readTestdataJson } from "@dyn-rt/test-support";
import { DefaultFnRegistry, argI64, registerFn } from "@dyn-rt/fn-kernel";
import type { FnRegistry } from "@dyn-rt/fn-kernel";
import type { Message } from "@dyn-rt/jupyter-protocol";
import { asMap, scalarString } from "@dyn-rt/reflect";

/** Reads a shared fn-kernel fixture from `libs/testdata/fn-kernel/` (ADR 0004 tier 2 — shared with other languages' ports). */
export function fnKernelFixture(name: string): string {
  return readTestdata("fn-kernel", name);
}

interface NotebookCell {
  cell_type: string;
  id?: string;
  source: string | string[];
}

/** Shared nbformat code-cell extraction over a fixture JSON string: the first code cell as `[cellId, source]` — `source` joins the nbformat line-array form. */
export function codeCellOfText(text: string, fixture: string): [string, string] {
  const notebook = JSON.parse(text) as { cells: NotebookCell[] };
  for (const cell of notebook.cells) {
    if (cell.cell_type !== "code") {
      continue;
    }
    const id = cell.id ?? "";
    const source = Array.isArray(cell.source) ? cell.source.join("") : cell.source;
    return [id, source];
  }
  throw new Error(`no code cell in fixture ${fixture}`);
}

/** Loads an `.ipynb` fn-kernel fixture and returns its first code cell as `[cellId, source]`. */
export function codeCellOf(fixture: string): [string, string] {
  return codeCellOfText(fnKernelFixture(fixture), fixture);
}

/** Reads a shared manipulation-kernel fixture from `libs/testdata/manipulation-kernel/` (ADR 0004 tier 2). */
export function manipFixture(name: string): string {
  return readTestdata("manipulation-kernel", name);
}

/** Loads a manipulation-kernel `.ipynb` fixture's first code cell as `[cellId, source]`. */
export function manipCodeCellOf(fixture: string): [string, string] {
  return codeCellOfText(manipFixture(fixture), fixture);
}

/** An fn registry with `add` (a+b) and `double` (2*x) registered. */
export function registryWithBasics(): DefaultFnRegistry {
  const registry = DefaultFnRegistry.new();
  registerFn(registry, "add", (args) => argI64(args, "a") + argI64(args, "b"));
  registerFn(registry, "double", (args) => argI64(args, "x") * 2);
  return registry;
}

/** Builds a code cell with one toml directive tagged `uri` and `body`. */
export function cell(uri: string, body: string): string {
  return `\`\`\`toml ${uri}\n${body}\n\`\`\`\n`;
}

/** A key-router lookup cell with only a `key` (default hashmap processor). */
export function lookupCell(keyToml: string): string {
  return cell("dynrt://key-router-kernel/lookup", `key = ${keyToml}\n`);
}

/** Reads the `text/plain` data of an execute_result broadcast, if present. */
export function resultText(msg: Message): string | undefined {
  const content = asMap(msg.envelope.content);
  if (content === undefined) return undefined;
  const data = asMap(content["data"]);
  if (data === undefined) return undefined;
  return scalarString(data["text/plain"]);
}

/** Reads the `evalue` of an error broadcast, if present. */
export function errorText(msg: Message): string | undefined {
  const content = asMap(msg.envelope.content);
  if (content === undefined) return undefined;
  return scalarString(content["evalue"]);
}

/** Reads the `status` of an execute_reply. */
export function replyStatus(msg: Message): string | undefined {
  const content = asMap(msg.envelope.content);
  if (content === undefined) return undefined;
  return scalarString(content["status"]);
}

/** Registers `add`/`double` on a shared registry handle. */
export function registerBasics(registry: FnRegistry): void {
  registerFn(registry, "add", (args) => argI64(args, "a") + argI64(args, "b"));
  registerFn(registry, "double", (args) => argI64(args, "x") * 2);
}

// Re-exported so the suites can parse any fixture directly when needed.
export { readTestdataJson };
