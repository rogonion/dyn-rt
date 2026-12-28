// The DEFAULT [`ScriptEvaluator`] adapter: plain JavaScript evaluation with a
// plain `eval()` in the CURRENT PROGRAM CONTEXT — NOT `node:vm`, NOT a
// sandbox. Full-trust: the kernel runs whatever the trusted notebook's cell
// says, in-process, with full access to the program (that is the point of the
// kernel; only trusted notebooks may use it).
//
// The eval is INDIRECT (`const globalEval = eval; globalEval(code)`): an
// indirect eval call runs in the GLOBAL scope, so `var`/function declarations
// and global lexical bindings (`let`/`const`) created by one cell SURVIVE
// into later cells — REPL-like state across runs of the same kernel process.

import type { ScriptEvaluator } from "../domain/kernel.ts";

/**
 * Evaluates JS source via an indirect `eval` in the global scope of the
 * current program context. Full-trust, not a sandbox — do NOT route
 * untrusted notebooks here.
 */
export class PlainEvalScriptEvaluator implements ScriptEvaluator {
  static new(): PlainEvalScriptEvaluator {
    return new PlainEvalScriptEvaluator();
  }

  async evalScript(code: string): Promise<unknown> {
    // Indirect eval: assigning `eval` to another name makes the call indirect
    // (ECMA-262 19.2.1.1), so the code runs in the global scope rather than
    // this function's local scope. Global-scope bindings therefore persist
    // across evalScript calls (REPL-like). Plain eval — no node:vm, no
    // sandboxing, full access to the current program context.
    const globalEval = eval;
    return globalEval(code);
  }
}
