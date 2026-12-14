// key-router-kernel adapters (ADR 0018/0019/0023/0024), port of
// libs/rust/runtime/key-router-kernel/src/adapters/mod.rs: the DEFAULT
// implementations of the domain ports — `registry.ts` (`KeyRegistry` core +
// `DefaultLookupRegistry` handle), `processors.ts` (the built-in
// `HashmapLookupProcessor` / `JsonpathLookupProcessor` /
// `TypeLookupProcessor`), `kernel/` (`DefaultKeyRouterKernel`,
// `KeyRouterProvisioner`, `registerOn`, `wireRouter`), and `directives.ts`
// (typed directive builders).

export * from "./registry.ts";
export * from "./processors.ts";
export * from "./directives.ts";
export * from "./kernel/mod.ts";
