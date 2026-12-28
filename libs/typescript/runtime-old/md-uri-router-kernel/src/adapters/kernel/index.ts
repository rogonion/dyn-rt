// The kernel adapters of md-uri-router-kernel (ADR 0018/0019/0024). The Rust
// `adapters/kernel/mod.rs` maps to `mod.ts`; this index re-exports it plus
// the `default` and `pattern_registry` submodules.

export * from "./mod.ts";
export * from "./default.ts";
export * from "./pattern_registry.ts";
