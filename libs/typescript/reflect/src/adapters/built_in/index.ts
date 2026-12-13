// Built-in adapters: the per-kind operations over native values (port of
// libs/rust/reflect/src/adapters/built_in/*). One file per type category;
// the application layer dispatches on `reflectRef`.

export * as scalar from "./scalar.js";
export * as sequence from "./sequence.js";
export * as map from "./map.js";
export * as struct from "./struct.js";
export * as enumAdapter from "./enum.js";
export * as indirection from "./indirection.js";
export * as unknown from "./unknown.js";
