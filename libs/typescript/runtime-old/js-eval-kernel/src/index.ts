// dyn-rt js-eval-kernel module (ADR 0022: an ENDPOINT kernel — it executes,
// it never routes): a jupyter-server **leaf kernel** evaluating the plain-JS
// body of a `dynrt://js-eval/run` directive (js/javascript/mjs fence) with a
// plain `eval()` in the current program context — NOT node:vm, NOT a sandbox;
// FULL-TRUST, trusted notebooks only. Routed by
// @dyn-rt/md-uri-router-kernel (or session-bound directly); never routes.
//
// The directive grammar is fixed (one op, raw-source body — no args table);
// the `.ipynb` testdata under libs/testdata/js-eval-kernel/ is TS-only (Rust
// has no eval kernel). What is adapter, not domain, is HOW the source is
// evaluated: the `ScriptEvaluator` port, defaulting to
// `PlainEvalScriptEvaluator` (indirect eval in the global scope, so
// global-scope bindings persist across cells, REPL-like).
//
// Layers, split by subdomain (`{domain|adapters}/` — no application layer;
// the execute flow is the composite `JsEvalKernel` port's default
// `executeCell` free function, ADR 0024):
// - `domain/eval.ts` — op URI constants, the `dynrt://js-eval/*` directive
//   grammar (discovery helpers) + iopub message builders;
//   `domain/kernel.ts` — the `ScriptEvaluator` port, the composite
//   `JsEvalKernel` port, and the `executeCell` execute flow.
// - `adapters/evaluator.ts` — `PlainEvalScriptEvaluator` (plain indirect
//   eval); `adapters/directives.ts` — the typed directive builders
//   (`EvalPayload` / `EvalCell`); `adapters/kernel/` —
//   `DefaultJsEvalKernel` (`default.ts`), `JsEvalKernelProvisioner` +
//   `registerOn` (`mod.ts`, kernelspec `js-eval`).

export * from "./error.ts";
export * as domain from "./domain/index.ts";
export * as adapters from "./adapters/index.ts";
export * from "./domain/index.ts";
export * from "./adapters/index.ts";
