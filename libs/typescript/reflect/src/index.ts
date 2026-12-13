// dyn-rt reflect module (ADR 0010): runtime reflection over native JS/TS
// values — kind routing (domain), whole-value operations (application),
// per-kind built-in adapters and format extensions (adapters). Port of
// libs/rust/reflect; TS needs no trait machinery, runtime introspection does
// the routing.

export * from "./domain.ts";
export * from "./error.ts";
export * from "./application.ts";
export * as adapters from "./adapters/index.ts";
