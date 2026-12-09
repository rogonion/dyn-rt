# dyn-rt-md-uri-router-kernel

The dyn-rt **URI router kernel** of the jupyter-server runtime (ADR 0018/0019):
a markdown kernel (`dynrt` spec) that routes each code cell to an ordinary
server kernel by matching the **first un-stamped directive's absolute URI +
format token** against a [`UriKernelRegistry`]. There is no kernel-config
directive — the directive's URI + code format ARE the kernel config.

A code cell is markdown; a fenced block whose info string is
`<format> <absolute-URI>` (e.g. ` ```toml dynrt://rust-fn-kernel/invoke `)
is a **directive** (`dyn-rt-md-directive` over `dyn-rt-uri`; any scheme works —
`mailto:`, `https:`, …). URI patterns are matched with `dyn-rt-uri-matcher`.

## Per `execute_request`, the router does only two tasks

1. **Extract** the cell's directives (comrak-markdown AST) and **find the
   kernel**: `registry.find(&first.uri, &first.format)` on the first
   UN-stamped directive. No directive, no match, or a match on the router's own
   `dynrt` spec → typed error.
2. **Stamp and forward**: the routed directive is stamped in-band —
   `<!--dynrt-stamp-start-->` … directive fence …
   ` ```text dynrt://md-uri-router-kernel/proxied-by?chain=<ids>&target=<uri> ` …
   `<!--dynrt-stamp-end-->` — the whole AST is re-rendered to markdown, the
   parsed directives are cached in the envelope metadata (`dynrt.directives`,
   JSON — uniform for in-process and wire transports), and the ORIGINAL message
   with the stamped code is forwarded through the `KernelRouter` port
   (`ServerKernelRouter` over the server's `DefaultKernelManager`) to the
   target kernel. The reply passes straight back.

When the cell comes back to a router (multi-hop), the **next un-stamped**
directive is routed; only when ALL directives are stamped is there nothing left
to route — that is also the loop guard (every hop stamps one directive, so a
cycle terminates in an error).

## Layers

- `src/domain/kernel.rs` — stamp address/boundaries, `DIRECTIVES_CACHE_KEY`,
  and the ports: `UriKernelRegistry` (register/find; XOR within a dimension,
  AND across uri-pattern/format dimensions, first match wins; overridable —
  the kernel exposes `registry()` / `set_registry()`) and `KernelRouter`.
- `src/application/kernel/` — `PatternUriKernelRegistry` (default registry,
  uri-matcher backed), `directives.rs` (extract, stamp build/read, `unstamped`
  / `first_unstamped` / `stamped_directives` iterators plus the uri+format
  query HOFs `unstamped_matching` / `stamped_matching`, `insert_stamp`,
  `render_cell`, `strip_stamped`; `StampedDirective` carries the directive's
  vec `index` — the occurrence identity for duplicate uri+format tags), and
  `MdUriRouterKernel` (the proxy).
- `src/adapters/kernel.rs` — `ServerKernelRouter`, `MdUriRouterKernelProvisioner`
  (seeds the shared registry from each spec's `uri_patterns`/`formats`
  metadata), `compose_in_process_server`.
- `src/adapters/envelope_cache.rs` — the `dynrt.directives` envelope cache
  (feature `serde-json`; serde_json imported only here, ADR 0002/0003).

## Example

````rust
use std::sync::Arc;
use dyn_rt_md_uri_router_kernel::application::kernel::{
    MdUriRouterKernel, PatternUriKernelRegistry,
};
use dyn_rt_md_uri_router_kernel::domain::kernel::UriKernelRegistry;

let registry = Arc::new(PatternUriKernelRegistry::new());
registry.register_uri("dynrt://rust-fn-kernel/**", "rust-fn").unwrap();
registry.register_format("yaml", "yaml-kernel").unwrap();
// registry.register(&["dynrt://ast/**"], &["toml"], "ast").unwrap(); // uri AND format
let kernel = MdUriRouterKernel::new(router, registry.clone());
// a cell whose first fence is ```toml dynrt://rust-fn-kernel/invoke``` routes to rust-fn
````

## Tests

Data-driven (ADR 0004): `.ipynb` fixtures in `libs/testdata/md-uri-router-kernel/`
drive the proxy suites (`tests/application/`, `tests/adapters/`); registry and
stamp/strip helpers have in-code case tables.
