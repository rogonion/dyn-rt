// Shared helpers for the md-uri-router-kernel test suites (ADR 0009), port
// of libs/rust/runtime/md-uri-router-kernel/tests/common/mod.rs: a stub
// `KernelRouter`, a real downstream `KernelBackend` (echo), fixture loaders
// reading the shared `libs/testdata/md-uri-router-kernel/` (ADR 0004 tier 2),
// and message-content readers.

import { readTestdata, readTestdataJson } from "@dyn-rt/test-support";
import { MicromarkParser } from "@dyn-rt/markdown";
import { extract } from "@dyn-rt/md-directive";
import type { Directives } from "@dyn-rt/md-directive";
import { Channel, EXEC, MSG, channelAsStr, newHeader, parseExecuteRequest, replyEnvelope } from "@dyn-rt/jupyter-protocol";
import type { EntityMap, ExecuteRequest, Message } from "@dyn-rt/jupyter-protocol";
import type { ExecutionContext, KernelBackend, KernelInfo, KernelReply, KernelSpec } from "@dyn-rt/jupyter-server";
import { PROTOCOL_VERSION } from "@dyn-rt/jupyter-protocol";
import { ServerError, defaultExecutionContext, toServerError } from "@dyn-rt/jupyter-server";
import { asMap, scalarBool, scalarString } from "@dyn-rt/reflect";
import { debugStr } from "@dyn-rt/uri";

import { cachedDirectives } from "../src/adapters/envelope_cache.ts";
import { stampChains, stampDirectives, stampedDirectives, unstamped } from "../src/domain/directives.ts";
import type { KernelRouter } from "../src/domain/kernel.ts";
import { DIRECTIVES_CACHE_KEY } from "../src/domain/kernel.ts";

// ---------------------------------------------------------------------------
// fixtures
// ---------------------------------------------------------------------------

/** Reads a shared md-uri-router-kernel fixture from `libs/testdata/md-uri-router-kernel/` (ADR 0004 tier 2). */
export function mdUriRouterKernelFixture(name: string): string {
  return readTestdata("md-uri-router-kernel", name);
}

interface NotebookCell {
  cell_type: string;
  id?: string;
  source: string | string[];
}

/**
 * Loads an `.ipynb` fixture from `libs/testdata/md-uri-router-kernel/` and
 * returns its first code cell as `[cellId, source]` — `source` joins the
 * nbformat line-array form (or is the plain string form).
 */
export function codeCellOf(fixture: string): [string, string] {
  const notebook = readTestdataJson("md-uri-router-kernel", fixture) as { cells: NotebookCell[] };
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
// Rust `{:?}` renderers for the expected strings
// ---------------------------------------------------------------------------

/** Rust `{:?}` of a `Vec<String>`: `["a", "b"]`. */
export function debugVec(items: string[]): string {
  return `[${items.map(debugStr).join(", ")}]`;
}

/** Rust `{:?}` of a `Vec<Vec<String>>`: `[["a"], ["b", "c"]]`. */
export function debugVecVec(items: string[][]): string {
  return `[${items.map(debugVec).join(", ")}]`;
}

/** Rust `{:?}` of an `Option<String>`: `Some("a")` / `None`. */
export function debugOption(value: string | undefined): string {
  return value === undefined ? "None" : `Some(${debugStr(value)})`;
}

// ---------------------------------------------------------------------------
// stub router + echo kernel
// ---------------------------------------------------------------------------

/**
 * A stub `KernelRouter`: records every routed `(kernel_name, code, cache)`
 * triple and answers with a canned stream + execute_reply. Fails for the
 * spec name `fail`.
 */
export class StubRouter implements KernelRouter {
  /** Every routed call: `(kernel_name, code, directives-cache metadata)`. */
  readonly routed: [string, string, string | undefined][] = [];

  async route(kernelName: string, message: Message, _ctx: ExecutionContext): Promise<KernelReply> {
    if (kernelName === "fail") {
      throw ServerError.kernel("downstream kernel exploded");
    }
    const content = asMap(message.envelope.content);
    if (content === undefined) {
      throw ServerError.invalidRequest("execute content is not a map");
    }
    let exec: ExecuteRequest;
    try {
      exec = parseExecuteRequest(content);
    } catch (err) {
      throw toServerError(err);
    }
    const cache = scalarString(message.envelope.metadata[DIRECTIVES_CACHE_KEY]);
    this.routed.push([kernelName, exec.code, cache]);
    const stream: Message = {
      envelope: replyEnvelope(message.envelope, MSG.STREAM, {
        name: "stdout",
        text: `proxied to ${kernelName}\n`,
      }),
      channel: Channel.Iopub,
    };
    const reply: Message = {
      envelope: replyEnvelope(message.envelope, MSG.EXECUTE_REPLY, {
        status: "ok",
        execution_count: 1,
        user_expressions: {},
      }),
      channel: Channel.Shell,
    };
    return { reply, broadcasts: [stream] };
  }
}

/**
 * A real downstream `KernelBackend` (kernelspec `echo`): parses the
 * forwarded cell itself and streams what it sees — the first un-stamped
 * directive's body plus the stamp info — proving proxied kernels receive the
 * full stamped code.
 */
export class EchoKernel implements KernelBackend {
  info(): KernelInfo {
    return {
      protocolVersion: PROTOCOL_VERSION,
      implementation: "echo-kernel",
      languageInfo: {
        name: "echo",
        version: "0.1",
        mimetype: "text/plain",
        fileExtension: ".echo",
      },
      banner: "echo kernel",
    };
  }

  async handle(request: Message, _ctx: ExecutionContext): Promise<KernelReply> {
    const content = asMap(request.envelope.content);
    if (content === undefined) {
      throw ServerError.invalidRequest("execute_request content is not a map");
    }
    let exec: ExecuteRequest;
    try {
      exec = parseExecuteRequest(content);
    } catch (err) {
      throw toServerError(err);
    }
    // downstream reads the envelope cache when present, else parses the code
    const set = cachedOrParse(request.envelope.metadata, exec.code);
    // the directive routed TO this kernel is the most recent stamp; fall
    // back to the first un-stamped directive (cell not routed through a router)
    const stamped = [...stampedDirectives(set)];
    const firstU = unstamped(set).next();
    const body = stamped.length > 0 ? (stamped[stamped.length - 1]!.directive.body ?? "") : ((firstU.done ? undefined : firstU.value)?.body ?? "<no directive>");
    const stamps = stampDirectives(set).length;
    const chains = [...stampChains(set)].map((c) => c.join("+"));
    const text = `echo sees: ${body} | stamps=${stamps} chains=[${chains.join(";")}]\n`;
    const stream: Message = {
      envelope: replyEnvelope(request.envelope, MSG.STREAM, {
        name: "stdout",
        text,
      }),
      channel: Channel.Iopub,
    };
    const reply: Message = {
      envelope: replyEnvelope(request.envelope, MSG.EXECUTE_REPLY, {
        status: "ok",
        execution_count: 1,
        user_expressions: {},
      }),
      channel: Channel.Shell,
    };
    return { reply, broadcasts: [stream] };
  }

  async interrupt(): Promise<void> {
    // no-op
  }

  async shutdown(_restart: boolean): Promise<void> {
    // no-op
  }
}

/**
 * Reads the envelope directives cache when present, else parses the code
 * (mirrors what downstream kernels do).
 */
export function cachedOrParse(metadata: EntityMap, code: string): Directives {
  const cached = cachedDirectives(metadata);
  if (cached !== undefined) {
    return cached;
  }
  return extract(code);
}

// ---------------------------------------------------------------------------
// message builders + readers
// ---------------------------------------------------------------------------

/** Builds a shell request message of `msgType` with an EntityMap content. */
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

/**
 * Builds a shell `execute_request` with explicit flags (the protocol builder
 * hardcodes `silent=false`).
 */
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

/** The default execution context (Rust `ExecutionContext::default()`). */
export function testCtx(): ExecutionContext {
  return defaultExecutionContext();
}

/** Reads a message content map field as a string, for assertions. */
export function contentStr(message: Message, key: string): string {
  const content = asMap(message.envelope.content);
  return (content !== undefined ? scalarString(content[key]) : undefined) ?? "<missing>";
}

/** Reads a message content map integer field as a string, for assertions. */
export function contentI64(message: Message, key: string): string {
  const content = asMap(message.envelope.content);
  const value = content !== undefined ? content[key] : undefined;
  return typeof value === "number" && Number.isInteger(value) ? String(value) : "<missing>";
}

/** Reads a message content map bool field as a string, for assertions. */
export function contentBool(message: Message, key: string): string {
  const content = asMap(message.envelope.content);
  const value = content !== undefined ? content[key] : undefined;
  return scalarBool(value) !== undefined ? String(scalarBool(value)) : "<missing>";
}

/** Renders a message as `channel:msg_type` for assertions. */
export function kindOf(message: Message): string {
  return `${channelAsStr(message.channel)}:${message.envelope.header.msgType}`;
}

/** The MicromarkParser used across the suites. */
export function parser(): MicromarkParser {
  return MicromarkParser.new();
}

/** A kernelspec for tests. */
export function spec(name: string, metadata: EntityMap): KernelSpec {
  return { name, displayName: name, language: name, metadata };
}
