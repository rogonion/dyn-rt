// dyn-rt md-uri-router-kernel module (ADR 0018/0019), port of
// libs/rust/runtime/md-uri-router-kernel: the dyn-rt **URI router kernel** of
// the jupyter-server runtime — a markdown kernel that routes each code cell to
// an ordinary server kernel by matching the first un-stamped directive's
// absolute URI + format token against a `UriKernelRegistry` (patterns via
// @dyn-rt/uri-matcher).
//
// The Jupyter protocol passes a kernel only `code`, `cell_id` and flags, so the
// code string is the metadata carrier: code cells contain markdown, and a
// fenced block whose info string is `<format> <absolute-URI>` is a directive
// (@dyn-rt/md-directive over @dyn-rt/uri). There is NO kernel-config directive
// — the directive's URI + code format ARE the kernel config:
//
// ```text
// ```toml dynrt://fn-kernel/invoke
// fn_name = "compute"
// ```
// ```
//
// Per `execute_request` the router: parses the cell; takes the first
// UN-stamped directive; resolves it via the registry (uri patterns XOR,
// formats XOR membership, AND across the two dimensions); stamps that
// directive in-band — `<!--dynrt-stamp-start-->` … directive fence …
// ```text dynrt://md-uri-router-kernel/proxied-by?chain=…&target=… ``` …
// `<!--dynrt-stamp-end-->` — re-renders the whole cell, caches the parsed
// directives in the envelope metadata (`dynrt.directives`, JSON), and forwards
// the original message downstream through the `KernelRouter` port
// (implemented by `ServerKernelRouter` over the server's `dispatchByName`).
// Downstream kernels are therefore ordinary `KernelBackend`s the server can
// also bind to a session directly; when the cell comes back to a router, the
// next un-stamped directive is routed — only when ALL directives are stamped
// is there nothing left to route, which is also the loop guard.
//
// Layers, split by subdomain (`{domain|adapters}/kernel/` — no application
// layer; the routing flow is the composite `UriRouterKernel` port's free
// function `routeCell`, ADR 0024):
// - `domain/kernel.ts` — the stamp address/boundaries, the cache key, the
//   `UriKernelRegistry` / `KernelRouter` role ports, and the composite
//   `UriRouterKernel` port (`routeCell` routing flow);
//   `domain/directives.ts` — the directive/stamp helpers (extract, stamp,
//   AST insert, strip).
// - `adapters/kernel/` — the DEFAULT adapters: `DefaultMdUriRouterKernel`
//   (`default.ts`), `PatternUriKernelRegistry` (`pattern_registry.ts`),
//   `ServerKernelRouter`, `MdUriRouterKernelProvisioner`,
//   `composeInProcessServer` (`mod.ts`); `adapters/envelope_cache.ts` — the
//   `dynrt.directives` envelope cache.

export * from "./error.ts";
export * as domain from "./domain/index.ts";
export * as adapters from "./adapters/index.ts";
export * from "./domain/index.ts";
export * from "./adapters/index.ts";
