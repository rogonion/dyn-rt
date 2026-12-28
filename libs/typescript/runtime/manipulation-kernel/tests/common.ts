// Shared helpers for the manipulation-kernel test suites (ADR 0009), port of
// libs/rust/runtime/manipulation-kernel/tests/common/mod.rs: shared .ipynb
// fixture loading (libs/testdata/manipulation-kernel/, tier 2), a registry
// with the manipulation fns + an `answer` fn (for invocation args), a cell
// runner through DefaultFnKernel, and message-content readers.

import { readTestdataJson } from "@dyn-rt/test-support";
import { DefaultFnKernel, DefaultFnRegistry, FnContext, registerFn } from "@dyn-rt/fn-kernel";
import type { FnRegistry } from "@dyn-rt/fn-kernel";
import { executeRequest, MSG } from "@dyn-rt/jupyter-protocol";
import type { Message } from "@dyn-rt/jupyter-protocol";
import { defaultExecutionContext } from "@dyn-rt/jupyter-server";
import { asMap, scalarString } from "@dyn-rt/reflect";

import { registerManipulation } from "../src/index.ts";

interface NotebookCell {
  cell_type: string;
  id?: string;
  source: string | string[];
}

/**
 * Loads an `.ipynb` fixture from `libs/testdata/manipulation-kernel/` (ADR
 * 0004 tier 2 — shared with other languages' ports) and returns its first
 * code cell as `[cellId, source]` — `source` joins the nbformat line-array
 * form (or is the plain string form).
 */
export function codeCellOf(fixtureName: string): [string, string] {
  const notebook = readTestdataJson("manipulation-kernel", fixtureName) as { cells: NotebookCell[] };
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

/** A registry with the manipulation fns plus `answer` (returns 42) for invocation-argument fixtures. */
export function registryWithManipulation(): DefaultFnRegistry {
  const registry = DefaultFnRegistry.new();
  registerManipulation(registry);
  registerFn(registry, "answer", () => 42);
  return registry;
}

/**
 * Runs `code` through a fresh DefaultFnKernel sharing the manipulation
 * registry, and summarizes the outcome as `status|result texts|error`.
 */
export async function runCell(code: string): Promise<string> {
  const registry: FnRegistry = registryWithManipulation();
  const kernel = DefaultFnKernel.new(registry, FnContext.new());
  const req = executeRequest(code, "cell-1", "s1", "tester");
  const reply = await kernel.handle(req, defaultExecutionContext());
  if (reply.reply === undefined) throw new Error("no reply");
  const status = replyStatus(reply.reply) ?? "";
  const results = reply.broadcasts
    .filter((m) => m.envelope.header.msgType === MSG.EXECUTE_RESULT)
    .flatMap((m) => {
      const text = resultText(m);
      return text === undefined ? [] : [text];
    });
  const error =
    reply.broadcasts
      .filter((m) => m.envelope.header.msgType === MSG.ERROR)
      .map((m) => errorText(m) ?? "")
      .find((text) => text !== "") ?? "";
  return `${status}|${results.join(",")}|${error}`;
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
