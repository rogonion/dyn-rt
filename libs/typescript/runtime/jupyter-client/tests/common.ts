// Shared helpers for the jupyter-client test suites (ADR 0009), port of
// libs/rust/runtime/jupyter-client/tests/common/mod.rs: a stub provisioner
// (re-declared here to keep this crate's tests independent of jupyter-server's
// test internals) plus the shared nbformat fixtures.
//
// TS adaptation: the Rust `entity_map!` / `box_reflect` builders collapse to
// plain object literals (a plain object IS the EntityMap), the `Mutex<Vec>`
// handled-log collapses to a plain array, and `result.is_err()` /
// `.err().map(|e| e.to_string())` / `format!("{:?}", vec)` collapse to the
// `okOf` / `errorMessageOf` / `debugVec` helpers below. ASYNC-FIRST
// (ADR 0025): the port impls and the `okOf` / `errorMessageOf` helpers are
// async — the helpers await the run closure.

import { readTestdata } from "@dyn-rt/test-support";
import { Channel, MSG, PROTOCOL_VERSION, replyEnvelope } from "@dyn-rt/jupyter-protocol";
import type { EntityMap, Message } from "@dyn-rt/jupyter-protocol";
import { ServerError } from "@dyn-rt/jupyter-server";
import type { ExecutionContext, KernelBackend, KernelInfo, KernelProvisioner, KernelReply, KernelSpec } from "@dyn-rt/jupyter-server";

/** Reads a shared fixture from `libs/testdata/nbformat/` (ADR 0004 tier 2). */
export function testdata(name: string): string {
  return readTestdata("nbformat", name);
}

/** A stub kernel: answers execute_request with one stream broadcast + ok reply. */
export class StubKernel implements KernelBackend {
  readonly handled: string[] = [];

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

  async handle(request: Message, _ctx: ExecutionContext): Promise<KernelReply> {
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

  async interrupt(): Promise<void> {}

  async shutdown(_restart: boolean): Promise<void> {}
}

/** Provisioner launching StubKernels for the given spec names. */
export class StubProvisioner implements KernelProvisioner {
  readonly specs: KernelSpec[];

  private constructor(specs: KernelSpec[]) {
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

  async launch(kernelName: string, _notebookMetadata?: EntityMap): Promise<KernelBackend> {
    if (this.specs.some((spec) => spec.name === kernelName)) {
      return new StubKernel();
    }
    throw ServerError.unknownKernel(kernelName);
  }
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
