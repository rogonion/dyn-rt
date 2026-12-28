// Shared helpers for the fn-kernel test suites (ADR 0009), port of
// libs/rust/runtime/fn-kernel/tests/common/mod.rs: fixture loaders reading
// the shared `libs/testdata/fn-kernel/` (ADR 0004 tier 2 — shared with the
// Rust port), basic registries, cell builders, message readers, and Rust
// `{:?}` renderers for the pinned expected strings.

import { readTestdata, readTestdataJson } from "@dyn-rt/test-support";
import type { Message } from "@dyn-rt/jupyter-protocol";
import { asMap, scalarNumber, scalarString } from "@dyn-rt/reflect";
import { debugStr } from "@dyn-rt/uri";

import { argI64, DefaultFnRegistry } from "../src/adapters/registry.ts";
import { FnContext } from "../src/domain/ctx.ts";
import { registerFn } from "../src/domain/kernel.ts";
import type { FnKernelError } from "../src/error.ts";

// ---------------------------------------------------------------------------
// fixtures
// ---------------------------------------------------------------------------

/** Reads a shared fn-kernel fixture from `libs/testdata/fn-kernel/` (ADR 0004 tier 2). */
export function fnKernelFixture(name: string): string {
  return readTestdata("fn-kernel", name);
}

interface NotebookCell {
  cell_type: string;
  id?: string;
  source: string | string[];
}

/**
 * Loads an `.ipynb` fixture from `libs/testdata/fn-kernel/` and returns its
 * first code cell as `[cellId, source]` — `source` joins the nbformat
 * line-array form (or is the plain string form).
 */
export function codeCellOf(fixture: string): [string, string] {
  const notebook = readTestdataJson("fn-kernel", fixture) as { cells: NotebookCell[] };
  for (const cell of notebook.cells) {
    if (cell.cell_type !== "code") {
      continue;
    }
    const id = cell.id ?? "";
    const source = Array.isArray(cell.source) ? cell.source.join("") : cell.source;
    return [id, source];
  }
  throw new Error(`fixture ${fixture} has no code cell`);
}

// ---------------------------------------------------------------------------
// registries
// ---------------------------------------------------------------------------

/** A registry with `add` (a+b) and `double` (2*x) registered. */
export function registryWithBasics(): DefaultFnRegistry {
  const registry = DefaultFnRegistry.new();
  registerFn(registry, "add", (args) => argI64(args, "a") + argI64(args, "b"));
  registerFn(registry, "double", (args) => argI64(args, "x") * 2);
  return registry;
}

/** A registry whose `read_ctx` returns the ctx value under "answer" (or -1). */
export function registryWithCtxReader(): DefaultFnRegistry {
  const registry = registryWithBasics();
  registerFn(registry, "read_ctx", (_args, ctx) => {
    const value = scalarNumber(ctx.get("answer"));
    return value !== undefined ? value : -1;
  });
  return registry;
}

// ---------------------------------------------------------------------------
// cell builders
// ---------------------------------------------------------------------------

/** Builds a code cell with one toml directive tagged `uri` and `body`. */
export function cell(uri: string, body: string): string {
  return `\`\`\`toml ${uri}\n${body}\n\`\`\`\n`;
}

/** Builds a code cell with two toml directives. */
export function cell2(uri1: string, body1: string, uri2: string, body2: string): string {
  return `\`\`\`toml ${uri1}\n${body1}\n\`\`\`\n\n\`\`\`toml ${uri2}\n${body2}\n\`\`\`\n`;
}

/** invoke cell for fn `add` with two value args a=20, b=22. */
export function invokeCellAdd(): string {
  return cell("dynrt://fn-kernel/invoke", 'fn_name = "add"\n\n[arguments.a]\ntype = "value"\nvalue = 20\n\n[arguments.b]\ntype = "value"\nvalue = 22\n');
}

/** invoke cell with an invocation arg: b = double(x=21). */
export function invokeCellNested(): string {
  return cell(
    "dynrt://fn-kernel/invoke",
    'fn_name = "add"\n\n[arguments.a]\ntype = "value"\nvalue = 2\n\n[arguments.b]\ntype = "invocation"\nfn_name = "double"\n\n[arguments.b.arguments.x]\ntype = "value"\nvalue = 21\n',
  );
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

/** Reads the `evalue` of an error broadcast, if present. */
export function errorText(msg: Message): string | undefined {
  const content = asMap(msg.envelope.content);
  if (content === undefined) {
    return undefined;
  }
  return scalarString(content["evalue"]);
}

/** Reads the `status` of an execute_reply. */
export function replyStatus(msg: Message): string | undefined {
  const content = asMap(msg.envelope.content);
  if (content === undefined) {
    return undefined;
  }
  return scalarString(content["status"]);
}

/** Convenience: the FnKernelError kind string for matches (Rust `err_kind`). */
export function errKind(err: FnKernelError): string {
  return err.kind;
}

// ---------------------------------------------------------------------------
// Rust `{:?}` renderers for the pinned expected strings
// ---------------------------------------------------------------------------

/** Rust `{:?}` of an `Option<i64>`: `Some(42)` / `None`. */
export function debugOptNum(value: number | undefined): string {
  return value === undefined ? "None" : `Some(${value})`;
}

/** Rust `{:?}` of an `Option<String>`: `Some("yes")` / `None`. */
export function debugOptStr(value: string | undefined): string {
  return value === undefined ? "None" : `Some(${debugStr(value)})`;
}
