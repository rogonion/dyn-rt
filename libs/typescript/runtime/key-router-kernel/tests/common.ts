// Shared helpers for the key-router-kernel test suites (ADR 0009), port of
// libs/rust/runtime/key-router-kernel/tests/common/mod.rs: cell builders, a
// stub `KernelRouter`, message-content readers, lookup registries
// pre-registered for the jsonpath and hashmap processors, and the shared
// `.ipynb` fixture loader (libs/testdata/key-router-kernel/, ADR 0004 tier 2 —
// shared with the Rust port; `codeCellOf` mirrors
// libs/typescript/runtime/md-directive/tests/common.ts).

import { readTestdataJson } from "@dyn-rt/test-support";
import type { EntityMap, Message } from "@dyn-rt/jupyter-protocol";
import { Channel, EXEC, MSG, newHeader, parseExecuteRequest, replyEnvelope } from "@dyn-rt/jupyter-protocol";
import type { ExecutionContext, KernelReply } from "@dyn-rt/jupyter-server";
import { ServerError } from "@dyn-rt/jupyter-server";
import { asMap, scalarString } from "@dyn-rt/reflect";
import type { KernelRouter } from "../src/domain/kernel.ts";
import { HASHMAP_PROCESSOR, JSONPATH_PROCESSOR, LookupKey, ResolvedDirective } from "../src/domain/kernel.ts";
import type { LookupRegistry } from "../src/domain/processor.ts";
import { registerNew } from "../src/domain/processor.ts";
import { DefaultLookupRegistry } from "../src/adapters/registry.ts";
import { DefaultFnRegistry, argI64, registerFn } from "@dyn-rt/fn-kernel";

// ---------------------------------------------------------------------------
// fixtures
// ---------------------------------------------------------------------------

interface NotebookCell {
  cell_type: string;
  id?: string;
  source: string | string[];
}

/**
 * Loads an `.ipynb` fixture from `libs/testdata/key-router-kernel/` and
 * returns its first code cell as `[cellId, source]` — `source` joins the
 * nbformat line-array form (or is the plain string form).
 */
export function codeCellOf(fixture: string): [string, string] {
  const notebook = readTestdataJson("key-router-kernel", fixture) as { cells: NotebookCell[] };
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
// cell builders
// ---------------------------------------------------------------------------

/** Builds a code cell with one fenced directive tagged `uri` and `body` (format `toml`). */
export function cell(uri: string, body: string): string {
  return `\`\`\`toml ${uri}\n${body}\n\`\`\`\n`;
}

/** A lookup cell with only a `key` (default hashmap processor). */
export function lookupCell(keyToml: string): string {
  return cell("dynrt://key-router-kernel/lookup", `key = ${keyToml}\n`);
}

/** A lookup cell with an explicit processor `type` and a `key`. */
export function lookupCellTyped(processorType: string, keyToml: string): string {
  return cell("dynrt://key-router-kernel/lookup", `type = "${processorType}"\nkey = ${keyToml}\n`);
}

/** The fn `add` invoke directive body (20 + 22). */
export const ADD_INVOKE_BODY = 'fn_name = "add"\n\n[arguments.a]\ntype = "value"\nvalue = 20\n\n[arguments.b]\ntype = "value"\nvalue = 22\n';

// ---------------------------------------------------------------------------
// registries
// ---------------------------------------------------------------------------

/**
 * A lookup registry with `$.refs.add` registered under the jsonpath
 * processor, pointing at the fn `add` invoke directive.
 */
export function registryWithJsonpathRef(): LookupRegistry {
  const registry = DefaultLookupRegistry.new();
  registerNew(registry, JSONPATH_PROCESSOR, "add-ref", LookupKey.new("$.refs.add"), ResolvedDirective.new("toml", "dynrt://fn-kernel/invoke", ADD_INVOKE_BODY));
  return registry;
}

/**
 * A lookup registry with a NUMBER key (42) under the default hashmap
 * processor, pointing at the fn `add` invoke directive.
 */
export function registryWithHashmapKey(): LookupRegistry {
  const registry = DefaultLookupRegistry.new();
  registerNew(registry, HASHMAP_PROCESSOR, "answer-ref", LookupKey.new(42), ResolvedDirective.new("toml", "dynrt://fn-kernel/invoke", ADD_INVOKE_BODY));
  return registry;
}

/**
 * An FnRegistry with `add` (a+b) and `double` (2*x) — for the e2e tests the
 * resolved directive invokes.
 */
export function registryWithBasicsFns(): DefaultFnRegistry {
  const registry = DefaultFnRegistry.new();
  registerFn(registry, "add", (args) => argI64(args, "a") + argI64(args, "b"));
  registerFn(registry, "double", (args) => argI64(args, "x") * 2);
  return registry;
}

// ---------------------------------------------------------------------------
// messages
// ---------------------------------------------------------------------------

/** Builds a shell message of `msgType` with `content`. */
export function requestOf(msgType: string, content: EntityMap): Message {
  return {
    envelope: {
      header: newHeader(msgType, "test-session", "tester"),
      parentHeader: null,
      metadata: {},
      content,
      buffers: [],
    },
    channel: Channel.Shell,
  };
}

/** Builds a shell `execute_request` with explicit flags. */
export function executeRequestFlags(code: string, cellId: string, silent: boolean): Message {
  return requestOf(MSG.EXECUTE_REQUEST, {
    [EXEC.CODE]: code,
    [EXEC.CELL_ID]: cellId,
    [EXEC.SILENT]: silent,
    [EXEC.STORE_HISTORY]: true,
    [EXEC.USER_EXPRESSIONS]: {},
    [EXEC.ALLOW_STDIN]: true,
    [EXEC.STOP_ON_ERROR]: true,
  });
}

/**
 * A stub `KernelRouter`: records every routed `(kernelName, code)` pair and
 * answers with a canned execute_reply. Fails for the spec name `fail`.
 */
export class StubRouter implements KernelRouter {
  /** Every routed call: `[kernelName, code]`. */
  readonly routed: [string, string][] = [];

  static new(): StubRouter {
    return new StubRouter();
  }

  async route(kernelName: string, message: Message, _ctx: ExecutionContext): Promise<KernelReply> {
    if (kernelName === "fail") {
      throw ServerError.kernel("downstream kernel exploded");
    }
    const content = asMap(message.envelope.content);
    if (content === undefined) {
      throw ServerError.invalidRequest("execute content is not a map");
    }
    const execReq = parseExecuteRequest(content);
    this.routed.push([kernelName, execReq.code]);
    return {
      reply: {
        envelope: replyEnvelope(message.envelope, MSG.EXECUTE_REPLY, {
          status: "ok",
          execution_count: 1,
          user_expressions: {},
        }),
        channel: Channel.Shell,
      },
      broadcasts: [],
    };
  }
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

/** Reads the `code` of an execute_request envelope. */
export function requestCode(msg: Message): string {
  const content = asMap(msg.envelope.content);
  if (content === undefined) {
    throw new Error("execute content is not a map");
  }
  return parseExecuteRequest(content).code;
}
