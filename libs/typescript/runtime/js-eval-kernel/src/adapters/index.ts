// js-eval-kernel adapters (ADR 0022/0024): the DEFAULT implementations of
// the domain ports — `evaluator.ts` (`PlainEvalScriptEvaluator`, plain
// indirect eval) and `kernel/` (`DefaultJsEvalKernel`,
// `JsEvalKernelProvisioner`, `registerOn`) — plus `directives.ts`, the typed
// directive builders (the payload is raw JS source, so no serde adapter is
// involved; only md-directive's `directive()` / `DirectiveCell` machinery).

export * from "./evaluator.ts";
export * from "./directives.ts";
export * from "./kernel/mod.ts";
