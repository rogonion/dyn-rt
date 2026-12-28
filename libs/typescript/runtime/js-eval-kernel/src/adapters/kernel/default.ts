// The DEFAULT [`JsEvalKernel`] adapter (ADR 0022/0024): the js-eval leaf
// kernel — a `KernelBackend` over a [`ScriptEvaluator`]. The execute flow is
// the composite port's default `executeCell`; this adapter adds the concrete
// evaluator default (`PlainEvalScriptEvaluator` — plain indirect eval, full
// trust), the bookkeeping counters, and the `KernelBackend` glue (info /
// handle / interrupt / shutdown).

import type { Message } from "@dyn-rt/jupyter-protocol";
import { Channel, MSG, PROTOCOL_VERSION, replyEnvelope } from "@dyn-rt/jupyter-protocol";
import type { ExecutionContext, KernelInfo, KernelReply, LanguageInfo } from "@dyn-rt/jupyter-server";
import { ServerError } from "@dyn-rt/jupyter-server";
import { asMap, scalarBool } from "@dyn-rt/reflect";

import { PlainEvalScriptEvaluator } from "../evaluator.ts";
import type { ScriptEvaluator } from "../../domain/kernel.ts";
import type { JsEvalKernel } from "../../domain/kernel.ts";
import { executeCell } from "../../domain/kernel.ts";

/** The package version reported in `kernel_info_reply` (Rust `env!("CARGO_PKG_VERSION")`). */
const PACKAGE_VERSION = "1.0.0";

/**
 * The default js-eval-kernel: evaluates the JS body of every
 * `dynrt://js-eval/*` directive in the code cell through its evaluator
 * (default: plain indirect `eval` in the current program context —
 * full-trust, not a sandbox).
 */
export class DefaultJsEvalKernel implements JsEvalKernel {
  private readonly evaluatorValue: ScriptEvaluator;
  private executionCountValue = 0;
  private interruptedFlag = false;
  private readonly shutdownsList: boolean[] = [];

  private constructor(evaluator: ScriptEvaluator) {
    this.evaluatorValue = evaluator;
  }

  /**
   * `undefined` evaluator -> the default `PlainEvalScriptEvaluator` (plain
   * indirect eval, full-trust); pass a custom `ScriptEvaluator` (e.g. a
   * sandboxed impl) to replace the eval seam.
   */
  static new(evaluator?: ScriptEvaluator): DefaultJsEvalKernel {
    return new DefaultJsEvalKernel(evaluator ?? PlainEvalScriptEvaluator.new());
  }

  /** The script evaluator as a handle. */
  evaluatorHandle(): ScriptEvaluator {
    return this.evaluatorValue;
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

  // -- the composite JsEvalKernel port --

  evaluator(): ScriptEvaluator {
    return this.evaluatorValue;
  }

  // -- KernelBackend --

  info(): KernelInfo {
    return {
      protocolVersion: PROTOCOL_VERSION,
      implementation: "js-eval-kernel",
      languageInfo: {
        name: "typescript",
        version: PACKAGE_VERSION,
        mimetype: "text/typescript",
        fileExtension: ".ts",
      } satisfies LanguageInfo,
      banner: "js-eval-kernel: eval JS via dynrt://js-eval/run (plain eval, full-trust — not a sandbox)",
    };
  }

  async handle(request: Message, ctx: ExecutionContext): Promise<KernelReply> {
    const msgType = request.envelope.header.msgType;
    switch (msgType) {
      case MSG.EXECUTE_REQUEST: {
        this.executionCountValue += 1;
        this.interruptedFlag = false;
        const count = this.executionCountValue;
        return await executeCell(this, request, ctx, count);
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
        throw ServerError.invalidRequest(`js-eval-kernel does not handle msg_type: ${msgType}`);
    }
  }

  async interrupt(): Promise<void> {
    this.interruptedFlag = true;
  }

  async shutdown(restart: boolean): Promise<void> {
    this.shutdownsList.push(restart);
  }
}
