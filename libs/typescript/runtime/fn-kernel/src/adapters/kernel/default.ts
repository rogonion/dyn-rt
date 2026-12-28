// The DEFAULT [`FnKernel`] adapter (ADR 0024), port of
// libs/rust/runtime/fn-kernel/src/adapters/kernel/default.rs: the fn leaf
// kernel — a `KernelBackend` over a shared `FnRegistry` + [`FnContext`]. The
// execute flow is the composite port's default `executeCell`; this adapter
// adds the concrete registry default, the bookkeeping counters, and the
// `KernelBackend` glue (info / handle / interrupt / shutdown).

import type { Directive } from "@dyn-rt/md-directive";
import type { EntityMap, Message } from "@dyn-rt/jupyter-protocol";
import { Channel, MSG, PROTOCOL_VERSION, replyEnvelope } from "@dyn-rt/jupyter-protocol";
import type { ExecutionContext, KernelInfo, KernelReply, LanguageInfo } from "@dyn-rt/jupyter-server";
import { ServerError } from "@dyn-rt/jupyter-server";
import { asMap, scalarBool } from "@dyn-rt/reflect";

import { DefaultFnRegistry } from "../registry.ts";
import { FnContext } from "../../domain/ctx.ts";
import type { FnKernel, FnRegistry } from "../../domain/kernel.ts";
import { defaultRunCtxOp, defaultRunCtxOpFields, executeCell } from "../../domain/kernel.ts";

/** The package version reported in `kernel_info_reply` (Rust `env!("CARGO_PKG_VERSION")`). */
const PACKAGE_VERSION = "1.0.0";

/**
 * The default fn-kernel: executes registered fns + ctx ops named by
 * `dynrt://fn-kernel/*` directives in the code cell.
 */
export class DefaultFnKernel implements FnKernel {
  private readonly registryValue: FnRegistry;
  private readonly ctxValue: FnContext;
  private executionCountValue = 0;
  private interruptedFlag = false;
  private readonly shutdownsList: boolean[] = [];

  private constructor(registry: FnRegistry, ctx: FnContext) {
    this.registryValue = registry;
    this.ctxValue = ctx;
  }

  /**
   * `undefined` registry/ctx -> fresh internal ones (manage them via
   * `registry()` / `ctx()`); pass shared ones to share state across kernel
   * instances.
   */
  static new(registry?: FnRegistry, ctx?: FnContext): DefaultFnKernel {
    return new DefaultFnKernel(registry ?? DefaultFnRegistry.new(), ctx ?? FnContext.new());
  }

  /** The shared registry as a handle (register/remove/merge through it). */
  registryHandle(): FnRegistry {
    return this.registryValue;
  }

  /** The shared session context as a cloneable handle (read-write; clone shares the store). */
  ctxHandle(): FnContext {
    return this.ctxValue.clone();
  }

  /** Direct in-process call: the real native value, no wire involved. */
  invoke(fnName: string, args: EntityMap): unknown {
    return this.registryValue.call(fnName, args, this.ctxValue);
  }

  /** The current execution count (number of execute_requests handled). */
  executionCount(): number {
    return this.executionCountValue;
  }

  /** Whether an interrupt was requested since the last execution. */
  interrupted(): boolean {
    return this.interruptedFlag;
  }

  /** The shutdown/restart flags seen so far. */
  shutdowns(): readonly boolean[] {
    return this.shutdownsList;
  }

  // -- the composite FnKernel port --

  registry(): FnRegistry {
    return this.registryValue;
  }

  ctx(): FnContext {
    return this.ctxValue;
  }

  runCtxOp(op: string, directive: Directive): unknown {
    return defaultRunCtxOp(this, op, directive);
  }

  runCtxOpFields(op: string, key?: string, value?: unknown): unknown {
    return defaultRunCtxOpFields(this, op, key, value);
  }

  // -- KernelBackend --

  info(): KernelInfo {
    return {
      protocolVersion: PROTOCOL_VERSION,
      implementation: "fn-kernel",
      languageInfo: {
        name: "typescript",
        version: PACKAGE_VERSION,
        mimetype: "text/plain",
        fileExtension: ".ts",
      } satisfies LanguageInfo,
      banner: "fn-kernel: execute registered fns via dynrt://fn-kernel/invoke",
    };
  }

  async handle(request: Message, ctx: ExecutionContext): Promise<KernelReply> {
    const msgType = request.envelope.header.msgType;
    switch (msgType) {
      case MSG.EXECUTE_REQUEST: {
        this.executionCountValue += 1;
        this.interruptedFlag = false;
        const count = this.executionCountValue;
        return executeCell(this, request, ctx, count);
      }
      case MSG.SHUTDOWN_REQUEST: {
        const content = asMap(request.envelope.content);
        const restart = (content !== undefined ? scalarBool(content["restart"]) : undefined) ?? false;
        this.shutdownsList.push(restart);
        return {
          reply: {
            envelope: replyEnvelope(request.envelope, MSG.SHUTDOWN_REPLY, { restart }),
            channel: Channel.Shell,
          },
          broadcasts: [],
        };
      }
      case MSG.INTERRUPT_REQUEST: {
        this.interruptedFlag = true;
        return {
          reply: {
            envelope: replyEnvelope(request.envelope, MSG.INTERRUPT_REPLY, {}),
            channel: Channel.Shell,
          },
          broadcasts: [],
        };
      }
      default:
        throw ServerError.invalidRequest(`fn-kernel does not handle msg_type: ${msgType}`);
    }
  }

  async interrupt(): Promise<void> {
    this.interruptedFlag = true;
  }

  async shutdown(restart: boolean): Promise<void> {
    this.shutdownsList.push(restart);
  }
}
