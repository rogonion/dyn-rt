// dyn-rt manipulation module (ADR 0010): get / set / delete / forEach over
// reflected data at a JSONPath, plus the DynObject entrypoint. Schema-free
// (conversion/validation live in the runtime kernel stack, not here) — port
// of libs/rust/manipulation. Hexagon inside: domain (PathCursor), application
// (use cases), adapters (string-path entry points).

export * from "./domain.ts";
export * from "./error.ts";
export * as application from "./application/index.ts";
export * as adapters from "./adapters/index.ts";
export { get, set, deleteAt, forEach, areEqual, areEqualWith, DynObject, type PathInput } from "./application/index.ts";
export { getStr, setStr, deleteStr, forEachStr } from "./adapters/index.ts";
