# dyn-rt-rust-fn-kernel

The rust function kernel of the jupyter-server runtime (ADR 0018/0019): an ordinary `KernelBackend` with kernelspec **`rust-fn`** that executes **registered rust functions** named by `dynrt.rust-fn-kernel.invoke` snippets in code cells. Reachable two ways via the plain server ports: a session binds `rust-fn` directly, or the [`md-router-kernel`](../md-router-kernel) routes a cell whose first `dynrt.md-router-kernel.config` names it (`name = "rust-fn"` or `tags = ["fn"]`).

## Cell format

````text
```toml dynrt.md-router-kernel.config
name = "rust-fn"
```

```toml dynrt.rust-fn-kernel.invoke
fn_name = "add"

[arguments.a]
type = "value"
value = 2

[arguments.b]
type = "invocation"        # native value produced by calling another registered fn
fn_name = "double"

[arguments.b.arguments.x]
type = "value"
value = 21
```
````

- The invoke snippet is text on the wire (toml primary; `json`/`yaml` via crate features) because it travels inside `code` — but once parsed, **args and results are native reflect values** (`Box<dyn Reflect>`): `type = "value"` args are normalized literals, `type = "invocation"` args call another registered fn (nested `arguments` supported recursively).
- Results render into `execute_result`'s `text/plain` via `reflect_stable_string`; in-process callers get the raw value (see below). Errors become an `error` iopub broadcast + `execute_reply` status `error`.

## The FnRegistry (standalone, shared)

```rust
use std::sync::Arc;
use dyn_rt_reflect::{entity_map, box_reflect};
use dyn_rt_rust_fn_kernel::application::kernel::{FnRegistry, RustFnKernel};

let registry = Arc::new(FnRegistry::new());
registry.register("add", |args: &dyn_rt_reflect::EntityMap| {
    Ok(box_reflect(args.get_i64("a").unwrap() + args.get_i64("b").unwrap()))
});

let kernel = RustFnKernel::new(Some(registry.clone())); // or None for an internal one
// external management even of an internal registry:
kernel.registry().register("extra", |_args| Ok(box_reflect(1i64)));
// registry ops: register / remove / merge / call / contains / names / len

// direct in-process call — raw reflect value, no protocol wrapping:
let value = kernel.invoke("add", &entity_map! { "a" => 40i64, "b" => 2i64 }).unwrap();
assert_eq!(value.reflect_as_any().downcast_ref::<i64>(), Some(&42));
```

`Arc<FnRegistry>` is shared by any number of kernel instances (and the provisioner), so functions registered once are visible everywhere. The kernel itself only reads the registry at execution time.

## Wiring into a composed server

```rust
use dyn_rt_md_router_kernel_old::adapters::kernel::{MdRouterKernelProvisioner, compose_in_process_server};
use dyn_rt_rust_fn_kernel::adapters::kernel::register_on;

let registry = std::sync::Arc::new(dyn_rt_rust_fn_kernel::FnRegistry::new());
// ... registry.register(...) ...
let provisioner = MdRouterKernelProvisioner::new();
register_on(&provisioner, registry); // serves spec "rust-fn" alongside "dynrt"
let server = compose_in_process_server(provisioner);
```

Alternatively `RustFnProvisioner::new(registry)` is a standalone `KernelProvisioner` for servers that don't use the router.

## Layers

- `src/domain/kernel.rs` — the invoke model.
- `src/application/kernel/` — `FnRegistry`, invoke parsing + recursive arg resolution (`invoke.rs`, incl. `to_native`), `RustFnKernel`.
- `src/adapters/kernel.rs` — `RustFnProvisioner`, `register_on`.
