// Built-in adapters: the per-kind operations over native values (port of
// libs/rust/reflect/src/adapters/built_in/*). One file per type category;
// the application layer dispatches on `reflectRef`.

export * as scalar from "./scalar.ts";
export * as sequence from "./sequence.ts";
export * as map from "./map.ts";
export * as struct from "./struct.ts";
export * as enumAdapter from "./enum.ts";
export * as indirection from "./indirection.ts";
export * as unknown from "./unknown.ts";
