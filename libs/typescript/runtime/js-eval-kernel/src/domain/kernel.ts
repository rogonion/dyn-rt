// js-eval-kernel domain, kernel subdomain (ADR 0022): an ENDPOINT (leaf)
// kernel — it executes, it never routes. The ports: [`ScriptEvaluator`] (the
// override seam: HOW JavaScript source is evaluated — the default is a plain
// indirect `eval` in the current program context, full-trust, NOT a sandbox;
// a sandboxed impl could replace it) and the composite [`JsEvalKernel`] port
// bundling it with the kernel engine (`KernelBackend`), supplying the whole
// execute flow as the free function [`executeCell`].
//
// The grammar (domain/eval.ts): a routed code cell carries fenced blocks
// tagged `dynrt://js-eval/run` with a js/javascript/mjs fence format; the
// fence body is the plain JS source — the whole payload, no args table.
//
// TS adaptation: Rust traits become interfaces; the trait DEFAULT method
// (`JsEvalKernel::execute_cell`) becomes the free function `executeCell`
// taking the port as first argument (ADR 0024, same pattern as fn-kernel and
// jupyter-server's ports) — any impl gets the composed behavior by delegating
// to it.

import type { Directives } from "@dyn-rt/md-directive";
import { extract } from "@dyn-rt/md-directive";
import type { Message } from "@dyn-rt/jupyter-protocol";
import { Channel, MSG, parseExecuteRequest, replyEnvelope } from "@dyn-rt/jupyter-protocol";
import type { ExecutionContext, KernelBackend, KernelReply } from "@dyn-rt/jupyter-server";
import { ServerError } from "@dyn-rt/jupyter-server";
import { asMap } from "@dyn-rt/reflect";

import { errorMessage, JsEvalKernelError } from "../error.ts";
import { errorMsg, executeResultMsg, ourDirectives } from "./eval.ts";
import { KERNEL_AUTHORITY } from "./eval.ts";

/**
 * PORT: how JavaScript source is evaluated. The default adapter is
 * `PlainEvalScriptEvaluator` (adapters/evaluator.ts) — a plain INDIRECT
 * `eval()` in the current program context, so global-scope bindings persist
 * across runs (REPL-like). This is the override seam: a sandboxed
 * implementation (e.g. over node:vm) could replace it without touching the
 * kernel. FULL-TRUST: the default runs whatever the cell says, in-process.
 */
export interface ScriptEvaluator {
  /**
   * Evaluates `code` and returns its completion value. Throws on any JS
   * error. ASYNC-FIRST (ADR 0025): returns a Promise — JS evaluation can
   * genuinely be async (top-level await, dynamic import) and a remote
   * evaluator shares this contract.
   */
  evalScript(code: string): Promise<unknown>;
}

/**
 * PORT (composite, ADR 0022/0024): what it means to BE a js-eval-kernel — an
 * ENDPOINT (leaf) [`KernelBackend`] (it executes, it never routes) that
 * evaluates the JS body of every `dynrt://js-eval/*` directive in a routed
 * code cell through its [`ScriptEvaluator`]. The execute flow is the free
 * function [`executeCell`]. The default adapter is `DefaultJsEvalKernel`
 * (adapters/kernel/default.ts).
 */
export interface JsEvalKernel extends KernelBackend {
  /** The script evaluator (the override seam). */
  evaluator(): ScriptEvaluator;
}

/**
 * The execute flow (the composite port's default `execute_cell`, as a free
 * function): process EVERY directive addressed to this kernel in document
 * order, evaluating each body, stopping at the first error (stop_on_error
 * semantics). Each run emits an `execute_result` (or in-band `error`) iopub
 * broadcast unless `silent`. `executionCount` is the adapter's bookkeeping
 * value embedded in broadcasts and the reply.
 */
export async function executeCell(kernel: JsEvalKernel, request: Message, _ctx: ExecutionContext, executionCount: number): Promise<KernelReply> {
  const content = asMap(request.envelope.content);
  if (content === undefined) {
    throw ServerError.invalidRequest("execute_request content is not a map");
  }
  const exec = parseExecuteRequest(content);

  let set: Directives;
  try {
    set = extract(exec.code);
  } catch (err) {
    throw ServerError.kernel(errorMessage(err));
  }

  const count = executionCount;
  const broadcasts: Message[] = [];
  let status = "ok";
  let handled = 0;
  for (const directive of ourDirectives(set)) {
    let value: unknown;
    let failure: JsEvalKernelError | undefined;
    try {
      value = await kernel.evaluator().evalScript(directive.body ?? "");
    } catch (err) {
      failure = err instanceof JsEvalKernelError ? err : JsEvalKernelError.eval(err);
    }
    handled += 1;
    if (failure !== undefined) {
      status = "error";
      if (!exec.silent) {
        broadcasts.push(errorMsg(request, failure));
      }
      break;
    }
    if (!exec.silent) {
      broadcasts.push(executeResultMsg(request, count, value));
    }
  }
  if (handled === 0) {
    status = "error";
    const err = JsEvalKernelError.noDirective(`no dynrt://${KERNEL_AUTHORITY}/* directive in cell`);
    if (!exec.silent) {
      broadcasts.push(errorMsg(request, err));
    }
  }

  const reply: Message = {
    envelope: replyEnvelope(request.envelope, MSG.EXECUTE_REPLY, {
      status,
      execution_count: count,
      user_expressions: {},
    }),
    channel: Channel.Shell,
  };
  return { reply, broadcasts };
}
