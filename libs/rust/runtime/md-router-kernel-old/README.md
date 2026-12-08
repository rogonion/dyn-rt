# dyn-rt-md-router-kernel-old (quarantined predecessor of `dyn-rt-md-uri-router-kernel`)

The dyn-rt **proxy kernel** of the jupyter-server runtime (ADR 0018/0019). The Jupyter protocol passes a kernel only `code` + `cell_id` + flags — never cell metadata — so for dyn-rt **the code string is the metadata carrier**: code cells are markdown, and the first fenced block tagged in its info string is the kernel request. The nbformat (`.ipynb`) is never extended, so any standard jupyter client can drive these notebooks unchanged.

## Directive syntax

````text
```toml dynrt.md-router-kernel.config
name = "rust-fn"
tags = ["fn", "local"]
capabilities = ["stream"]
```

```toml dynrt.rust-fn-kernel.invoke
fn_name = "compute"

[arguments.name]
type = "value"
value = "ada"
```
````

- The info string tags a fence: ` ```toml dynrt.<key> ` (space form) or url-like ` ```toml?dynrt=<key> `. First token = format (`toml` primary; `json`/`yaml` secondary via crate features), literal = payload. Plain fences are ordinary code. `<!--dynrt-directive-->` comments are optional annotations. The key is URI-like: dots = domain, `/` = path, `?` = query (`dynrt.md-router-kernel.config?op=run`).
- **Only the first `dynrt.md-router-kernel.config` snippet is processed** (first-come-first-serve; later same-tag blocks ignored). It is a **superset of the kernelspec shape**: `name`, `display_name`, `language`, plus `tags` / `capabilities` / `metadata`.
- The config directive's data shape is [`DirectiveKernelRequest`](src/domain/kernel.rs) (serde `Serialize`/`Deserialize`). The **generic directive machinery** — tag grammar, extraction into a stateful `DirectiveManager` (iterator + structured queries), and the serde adapter that constructs/(de)serializes directive payloads (`fence_of` / `fence_url_of` render an instance as a tagged fence, `DirectiveExt::cast::<T>()` / `Directive::from_typed` convert payload <-> typed shape, `DirectiveCell` composes a whole cell) — lives in **`dyn-rt-md-directive-old`** (`dyn_rt_md_directive_old::adapters::directive_serde`; format crates imported only there, ADR 0002/0003). Each kernel's own directive shape gets its own def type — this is md-router-kernel's, not a shared utility.

## Proxying (the whole point)

The md router kernel is a pure router. Per `execute_request` it parses the code, processes only the first config snippet, resolves it against the **server's kernelspecs** (exact `name`, then `tags`, then `capabilities` in declared order, matched against each spec's `metadata`), and forwards the **original message untouched** to that kernel via the `KernelRouter` port — `ServerKernelRouter` over the server's `DefaultKernelManager::dispatch_by_name` (start-or-get by spec name + normal dispatch). The downstream kernel's `KernelReply` passes straight back.

Consequences:

- Downstream kernels (rust-fn, jsonpath-notebook, …) are ordinary `KernelBackend`s registered in the server's provisioner — the server can bind a session to them **directly** (same port, no md-router-kernel involved), and proxied ones show up in `/api/kernels`.
- Per-cell hot switching: each cell's first config snippet may name a different kernel.
- Loop guards: a config naming the md router kernel's own spec (`dynrt`) is refused, AND every forwarded message is stamped in the envelope metadata (`dynrt.proxied_by` = proxy instance id, `dynrt.proxy_chain` = chain of proxy ids) — any md-router-kernel instance that receives an already-stamped message refuses to proxy again, so routing loops cannot form even in a distributed setup with several md-router-kernel instances.
- The md router kernel never interprets instruction blocks (`rust-fn-kernel.invoke`, …) — the downstream kernel parses the markdown AST itself.

## Wiring

```rust
use dyn_rt_md_router_kernel_old::adapters::kernel::{MdRouterKernelProvisioner, compose_in_process_server};
use dyn_rt_jupyter_server::domain::server::KernelSpec;

let provisioner = MdRouterKernelProvisioner::new(); // serves the "dynrt" proxy spec
provisioner.register_kernel(echo_spec(), || Box::new(EchoKernel)); // a downstream kernel
provisioner.set_default_kernel("echo"); // optional fallback for config-less cells
let server = compose_in_process_server(provisioner); // wires the router
```

Then any `dyn-rt-jupyter-client` (or a real jupyter client over a wire adapter) opens a session on a notebook — whose `metadata.kernelspec.name` is `dynrt` — and executes code cells; each cell's first `dynrt.md-router-kernel.config` snippet routes it.

## Layers

- `src/domain/kernel.rs` — the kernel-config key, the `DirectiveKernelRequest` data shape, and the `KernelRouter` port. (The generic directive model — `Directive`/`DirectiveKey`/`DirectiveQuery` — is `dyn-rt-md-directive-old`' `domain`.)
- `src/application/kernel/` — folding extracted directives into `CellDirectives` (via `dyn-rt-md-directive-old`' comrak extraction) + `MdRouterKernel` proxy; config parsing via `dyn-rt-reflect`'s deser helpers (features `toml`/`yaml`/`json`).
- `src/adapters/kernel.rs` — `ServerKernelRouter`, `MdRouterKernelProvisioner`, `compose_in_process_server`.
