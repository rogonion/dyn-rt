// js-eval-kernel domain, eval (ADR 0021/0022): the directive GRAMMAR of
// `dynrt://js-eval/*` — a fenced block tagged with the absolute run URI whose
// fence format is a JS token (`js`/`javascript`/`mjs`) and whose body is the
// plain JavaScript source to evaluate (that body IS the whole payload — no
// args table) — plus discovery helpers (`opPath`, `isRunPath`, `ourDirectives`)
// and the iopub `execute_result` / `error` message builders the execute flow
// broadcasts.
//
// TS adaptation: `Option<&Directive>` -> `Directive | undefined`;
// `Result<T, JsEvalKernelError>` -> throw `JsEvalKernelError`.

import type { Directive, Directives } from "@dyn-rt/md-directive";
import type { EntityMap, Message } from "@dyn-rt/jupyter-protocol";
import { Channel, MSG, replyEnvelope } from "@dyn-rt/jupyter-protocol";
import { stableString } from "@dyn-rt/reflect";
import { hostToUriString, pathToUriString } from "@dyn-rt/uri";

import { errorMessage } from "../error.ts";

/** The authority all of this kernel's op URIs live under. */
export const KERNEL_AUTHORITY = "js-eval";

/** The run op: `dynrt://js-eval/run` — its fence body is the JS source to eval. */
export const RUN_URI = "dynrt://js-eval/run";

/** The run op's path segment after the authority (`run`). */
export const RUN_PATH = "run";

/** The fence formats (code-block type tokens) this kernel accepts for the run directive. */
export const SPEC_FORMATS = ["js", "javascript", "mjs"] as const;

/** Whether a directive is addressed to this kernel (authority host `js-eval`). */
function ourAuthority(directive: Directive): boolean {
  return directive.uri.authority !== null && hostToUriString(directive.uri.authority.host) === KERNEL_AUTHORITY;
}

/**
 * The op path of a directive addressed to this kernel (`/run`), or `undefined`
 * when the authority does not match.
 */
export function opPath(directive: Directive): string | undefined {
  return ourAuthority(directive) ? pathToUriString(directive.uri.path) : undefined;
}

/** Whether `path` is the run op (`/run`). */
export function isRunPath(path: string): boolean {
  return path === `/${RUN_PATH}`;
}

/** All directives of a cell addressed to this kernel (authority `js-eval`), in document order. */
export function ourDirectives(set: Directives): Directive[] {
  return set.asSlice().filter(ourAuthority);
}

/**
 * Builds an iopub `execute_result` carrying the evaluated value:
 * `text/plain` is the value's stable string, plus `application/json` when the
 * value JSON-serializes (i.e. `JSON.stringify` does not return `undefined`).
 */
export function executeResultMsg(request: Message, count: number, value: unknown): Message {
  const data: EntityMap = {
    "text/plain": stableString(value),
  };
  const json = JSON.stringify(value);
  if (json !== undefined) {
    data["application/json"] = json;
  }
  return {
    envelope: replyEnvelope(request.envelope, MSG.EXECUTE_RESULT, {
      execution_count: count,
      data,
      metadata: {},
    }),
    channel: Channel.Iopub,
  };
}

/**
 * Builds an iopub `error` message for a failed run. `ename` is always
 * `JsEvalError`; `traceback` is the underlying error's stack when available
 * (unwrapped from the `cause` of an [`JsEvalKernelError`]).
 */
export function errorMsg(request: Message, err: unknown): Message {
  const message = errorMessage(err);
  const cause = (err as { cause?: unknown }).cause;
  const stack = cause instanceof Error && cause.stack !== undefined ? cause.stack : err instanceof Error && err.stack !== undefined ? err.stack : message;
  return {
    envelope: replyEnvelope(request.envelope, MSG.ERROR, {
      ename: "JsEvalError",
      evalue: message,
      traceback: [stack],
    }),
    channel: Channel.Iopub,
  };
}
