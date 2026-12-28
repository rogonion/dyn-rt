// key-router-kernel domain layer (ADR 0002/0023), port of
// libs/rust/runtime/key-router-kernel/src/domain/mod.rs: `kernel.ts` — op
// URIs, `LookupKey`, `ResolvedDirective`, and the composite `KeyRouterKernel`
// port (`resolveCell` resolve flow); `processor.ts` — the `LookupRegistry` +
// `LookupProcessor` ports + `RegisterMode`; `lookup.ts` — the lookup directive
// grammar + AST injection.

export * from "./kernel.ts";
export * from "./lookup.ts";
export * from "./processor.ts";
