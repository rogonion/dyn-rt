# dyn-rt-reference-router-kernel

The reference router kernel of the jupyter-server runtime (ADR 0018/0019): an ordinary `KernelBackend` with kernelspec **`reference-router`** that is a **router by lookup**. A routed code cell carries a `dynrt.reference-router-kernel.lookup` snippet naming a reference db type (`reference_db_type`, optional when the kernel has a default db) and an `op` (`resolve` default | `run`) — **the only snippet the router reads**. It then hands the **entire raw cell markdown** to the selected provider (exactly like the md-router-kernel hands raw code to downstream kernels); each provider lives in its own crate and recognizes its own directive tags in that code — e.g. the jsonpath provider ([`jsonpath-reference-provider`](../jsonpath-reference-provider)) matches a `key` against `JsonPathRegistry` patterns via the lineage index. Reachable two ways via the plain server ports: a session binds `reference-router` directly, or the [`md-router-kernel`](../md-router-kernel) routes a cell whose first `dynrt.md-router-kernel.config` names it (`name = "reference-router"` or `tags = ["lookup"]`).

## Cell format

````text
```toml dynrt.md-router-kernel.config
name = "reference-router"
```

```toml dynrt.reference-router-kernel.lookup   # the ONLY snippet the router reads
reference_db_type = "jsonpath"   # optional when the kernel has a default db
op = "run"                       # optional: "resolve" (default) | "run"
```

```toml dynrt.jsonpath-reference-provider.lookup   # the provider's OWN tag, in the same raw code
key = "$.refs.add"
```
````

- The router never parses provider-level content: it passes the whole raw `code` to `ReferenceProvider::find(code)`, and the provider recognizes its own tags (kafka events, SQL, … — any db type registers its own provider crate).

- `op = "resolve"` returns the matched [`Reference`] as the `execute_result` (`text/plain` = its stable string).
- `op = "run"` re-routes the referenced code to its kernel through the server's `KernelRouter` — the downstream kernel cannot tell it was proxied, and the original execution flags (`silent`, `store_history`, `allow_stdin`, `stop_on_error`, …) pass through untouched. `op` is a dyn-rt extension; the protocol only defines `execute_request` for code cells.
- A reference is wire-safe (strings only): inline `code` (form A), or `notebook` + `cell_id` (form B — read through the server's contents service first), plus an optional `kernel` name and free-form `props`.

## The ReferenceRegistry (standalone, shared)

````rust
use std::sync::Arc;
use dyn_rt_jsonpath_reference_provider::JsonPathReferenceIndex; // the provider crate
use dyn_rt_reference_router_kernel::application::kernel::ReferenceRegistry;
use dyn_rt_reference_router_kernel::domain::kernel::Reference;

let index = Arc::new(JsonPathReferenceIndex::new());
index.register(
    "$.refs.add",
    Reference {
        kernel: Some("rust-fn".to_string()),
        code: Some("```toml dynrt.rust-fn-kernel.invoke\nfn_name = \"add\"\n...\n```\n".to_string()),
        ..Default::default()
    },
)?;

let registry = Arc::new(ReferenceRegistry::new());
registry.register_provider(index.clone()); // db_type "jsonpath"
// bespoke databases register their own provider under their own db_type
````

`Arc<ReferenceRegistry>` is shared by any number of kernel instances (and the provisioner), so references registered once — even after the server is composed — are visible everywhere. Providers are `Arc<dyn ReferenceProvider>`; `find(code)` receives the ENTIRE raw cell markdown and recognizes its own directive tags in it — the router stays agnostic.

## Wiring into a composed server

```rust
use dyn_rt_md_router_kernel_old::adapters::kernel::{MdRouterKernelProvisioner, compose_in_process_server};
use dyn_rt_reference_router_kernel::adapters::kernel::{ReferenceRouterProvisioner, register_on};

let provisioner = MdRouterKernelProvisioner::new();
// ... register_on(&provisioner, rust_fn_registry) for rust-fn ...
let rr = ReferenceRouterProvisioner::new(registry, Some("jsonpath".to_string()));
register_on(&provisioner, rr.clone()); // serves spec "reference-router" alongside "dynrt"
let server = compose_in_process_server(provisioner);
rr.set_server(&server); // wire the server handles (router + contents service) after compose
```

Alternatively `ReferenceRouterProvisioner::new(registry, default_db)` is a standalone `KernelProvisioner` for servers that don't use the router (call `set_server` after the server is built).

## Layers

- `src/domain/kernel.rs` — the lookup/reference model + `ReferenceProvider` port.
- `src/application/kernel/` — `ReferenceRegistry`, lookup parsing (`invoke.rs`, router-level fields only), `ReferenceRouterKernel`. Providers are NOT here — they live in their own crates (e.g. [`jsonpath-reference-provider`](../jsonpath-reference-provider)) implementing `domain::kernel::ReferenceProvider`.
- `src/adapters/kernel.rs` — `ReferenceRouterProvisioner`, `register_on`.

## Tests

Data-driven suites mirror `src/` (`tests/application/`, `tests/adapters/`), with shared `.ipynb` fixtures in `libs/testdata/reference-router-kernel/` (also used by the TS port).
