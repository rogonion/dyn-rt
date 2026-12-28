// Shared helpers for the jupyter-server test suites (ADR 0009), port of
// libs/rust/runtime/jupyter-server/tests/common/mod.rs: a stub kernel +
// provisioner, message builders, the shared nbformat fixtures, and small
// Rust-`{:?}` renderers for the expected strings.
//
// TS adaptation: the Rust `entity_map!` / `box_reflect` builders collapse to
// plain object literals (a plain object IS the EntityMap), and the hand-built
// `execute_request` / `kernel_info_request` messages are exactly what the
// protocol crate's `executeRequest` / `kernelInfoRequest` builders produce
// (same content keys, session "session-test", username "tester").

import { readTestdata } from "@dyn-rt/test-support";
import { Channel, MSG, PROTOCOL_VERSION, executeRequest, kernelInfoRequest, replyEnvelope } from "@dyn-rt/jupyter-protocol";
import type { EntityMap, Message } from "@dyn-rt/jupyter-protocol";
import { ServerError } from "../src/error.ts";
import type { ExecutionContext, KernelBackend, KernelInfo, KernelProvisioner, KernelReply, KernelSpec } from "../src/domain/index.ts";

/** Reads a shared fixture from `libs/testdata/nbformat/` (ADR 0004 tier 2). */
export function testdata(name: string): string {
  return readTestdata("nbformat", name);
}

/**
 * A stub kernel: records the msg_types it handled; answers execute_request
 * with one stream broadcast + an ok execute_reply.
 */
export class StubKernel implements KernelBackend {
  readonly handled: string[] = [];
  interrupted = false;
  readonly shutdowns: boolean[] = [];

  info(): KernelInfo {
    return {
      protocolVersion: PROTOCOL_VERSION,
      implementation: "stub-kernel",
      languageInfo: {
        name: "stub",
        version: "0.1",
        mimetype: "text/plain",
        fileExtension: ".stub",
      },
      banner: "stub kernel",
    };
  }

  async handle(request: Message, _ctx: ExecutionContext) {
    this.handled.push(request.envelope.header.msgType);
    const reply: Message = {
      envelope: replyEnvelope(request.envelope, MSG.EXECUTE_REPLY, {
        status: "ok",
        execution_count: 1,
        user_expressions: {},
      }),
      channel: Channel.Shell,
    };
    const stream: Message = {
      envelope: replyEnvelope(request.envelope, MSG.STREAM, {
        name: "stdout",
        text: "stub output\n",
      }),
      channel: Channel.Iopub,
    };
    return { reply, broadcasts: [stream] };
  }

  async interrupt() {
    this.interrupted = true;
  }

  async shutdown(restart: boolean) {
    this.shutdowns.push(restart);
  }
}

/** A provisioner that launches StubKernels for the specs it was given. */
export class StubProvisioner implements KernelProvisioner {
  readonly specs: KernelSpec[];

  constructor(specs: KernelSpec[]) {
    this.specs = specs;
  }

  static new(names: string[]): StubProvisioner {
    return new StubProvisioner(
      names.map((name) => ({
        name,
        displayName: `Stub ${name}`,
        language: "stub",
        metadata: {},
      })),
    );
  }

  listSpecs(): KernelSpec[] {
    return this.specs.map((spec) => ({ ...spec, metadata: { ...spec.metadata } }));
  }

  async launch(kernelName: string, _notebookMetadata?: EntityMap) {
    if (this.specs.some((spec) => spec.name === kernelName)) {
      return new StubKernel();
    }
    throw ServerError.unknownKernel(kernelName);
  }
}

/** Builds a shell `execute_request` message with the given code/cell_id. */
export function executeRequestMsg(code: string, cellId: string): Message {
  return executeRequest(code, cellId, "session-test", "tester");
}

/** Builds a shell `kernel_info_request` message. */
export function kernelInfoRequestMsg(): Message {
  return kernelInfoRequest("session-test", "tester");
}

/** A default execution context for tests. */
export function testCtx(sessionId: string): ExecutionContext {
  return { sessionId };
}

/** Runs `run`, returning the thrown error's message (`"no error"` when none) — Rust `.err().map(|e| e.to_string())`. */
export async function errorMessageOf(run: () => Promise<unknown> | unknown): Promise<string> {
  try {
    await run();
    return "no error";
  } catch (err) {
    return err instanceof Error ? err.message : String(err);
  }
}

/** Runs `run`, returning whether it did NOT throw — Rust `result.is_ok()` / `is_err()`. */
export async function okOf(run: () => Promise<unknown> | unknown): Promise<boolean> {
  try {
    await run();
    return true;
  } catch {
    return false;
  }
}

/** Rust `{:?}` of a `Vec<String>`: `["a", "b"]`. */
export function debugVec(values: string[]): string {
  return `[${values.map((v) => JSON.stringify(v)).join(", ")}]`;
}

/** Rust `{:?}` of an `Option<String>`: `Some("x")` / `None`. */
export function debugOption(value: string | undefined): string {
  return value === undefined ? "None" : `Some(${JSON.stringify(value)})`;
}
