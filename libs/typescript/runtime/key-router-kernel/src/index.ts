// dyn-rt key-router-kernel module (ADR 0018/0019/0023/0024), port of
// libs/rust/runtime/key-router-kernel: a **middleware kernel** behind the
// `dynrt` router. It resolves a `dynrt://key-router-kernel/lookup` directive's
// `key` — ANY hashable value, not just strings — against a shared
// `LookupRegistry` port, injects the resolved directive into the cell as a
// new un-stamped fence, and sends the whole cell back to the `dynrt` router
// for the next hop (the stamp chain is the loop guard). It never executes
// cells itself.
//
// The registry is processor-based (ADR 0023): a central map of
// `LookupKey -> ResolvedDirective` plus registered `LookupProcessor`s. The
// lookup directive's optional `type` field picks the processor (`"hashmap"`
// default = exact full-comparison lookup; `"jsonpath"` = canonicalized path
// patterns with lineage/score matching; `"type"` = type-key lookup).
// Processors get `canonicalize` (pre-registration) and
// `onRegistered`/`onRemoved` hooks so they can build and maintain their own
// indexes — one registry can hold jsonpath, type, or any other key kind side
// by side.
//
// Layers, split by subdomain (`{domain|adapters}/kernel/` — no application
// layer; the resolve flow is the composite `KeyRouterKernel` port's free
// function `resolveCell`, ADR 0024):
// - `domain/kernel.ts` — op URI consts, `LookupKey`, `ResolvedDirective`,
//   the `KernelRouter` back-channel, and the composite `KeyRouterKernel` port
//   (`resolveCell`); `domain/processor.ts` — the `LookupRegistry` +
//   `LookupProcessor` ports + `RegisterMode`; `domain/lookup.ts` — the lookup
//   directive grammar + AST injection.
// - `adapters/registry.ts` — `KeyRegistry` core + `DefaultLookupRegistry`;
//   `adapters/processors.ts` — built-in hashmap/jsonpath/type processors;
//   `adapters/kernel/` — `DefaultKeyRouterKernel` (`default.ts`),
//   `KeyRouterProvisioner` + `registerOn` + `wireRouter` (`mod.ts`,
//   kernelspec `key-router`); `adapters/directives.ts` — typed lookup-
//   directive builders.

export * from "./error.ts";
export * as domain from "./domain/index.ts";
export * as adapters from "./adapters/index.ts";
export * from "./domain/index.ts";
export * from "./adapters/index.ts";
