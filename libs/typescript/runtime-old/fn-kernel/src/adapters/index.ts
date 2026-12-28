// fn-kernel adapters (ADR 0018/0019/0024): the DEFAULT implementations of
// the domain ports — `registry.ts` (`DefaultFnRegistry`) and `kernel/`
// (`DefaultFnKernel`, `FnKernelProvisioner`, `registerOn`) — plus
// `directives.ts`, the typed directive builders (payload (de)serialization
// machinery lives in @dyn-rt/md-directive's serde adapter).

export * from "./registry.ts";
export * from "./directives.ts";
export * from "./kernel/mod.ts";
