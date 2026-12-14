// dyn-rt fn-kernel module (ADR 0018/0019/0024, URI-directive rewrite), port
// of libs/rust/runtime/fn-kernel: a jupyter-server **leaf kernel** executing
// registered functions named by a `dynrt://fn-kernel/invoke` directive in a
// routed code cell, with a shared read-write session `FnContext` manipulated
// via `dynrt://fn-kernel/ctx/*` directives. Routed by
// @dyn-rt/md-uri-router-kernel (or session-bound directly); never routes.
//
// The package is language-neutral at the directive level — the op URIs, the
// payload grammar and the `.ipynb` testdata are shared with other languages'
// fn-kernel ports (e.g. Rust). What is TS-specific is the DEFAULT registry of
// JS functions, which is an adapter, not the domain.
//
// Layers, split by subdomain (`{domain|adapters}/kernel/` — no application
// layer; the execute flow is the composite `FnKernel` port's default
// `executeCell` free function, ADR 0024):
// - `domain/kernel.ts` — op URI constants, `InvokeSpec`, the `FnRegistry`
//   role port, and the composite `FnKernel` port (`executeCell` execute flow);
//   `domain/ctx.ts` — `FnContext`; `domain/invoke.ts` — the
//   `dynrt://fn-kernel/*` directive grammar + iopub message builders.
// - `adapters/registry.ts` — `DefaultFnRegistry` (in-memory JS functions);
//   `adapters/kernel/` — `DefaultFnKernel` (`default.ts`),
//   `FnKernelProvisioner` + `registerOn` (`mod.ts`, kernelspec `fn`);
//   `adapters/directives.ts` — the typed directive builders.

export * from "./error.ts";
export * as domain from "./domain/index.ts";
export * as adapters from "./adapters/index.ts";
export * from "./domain/index.ts";
export * from "./adapters/index.ts";
