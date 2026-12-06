# dyn-rt-super-kernel

The dyn-rt kernel backend of the jupyter-server runtime (ADR 0018/0019). The Jupyter Messaging Protocol passes a kernel only `code` + `cell_id` + execution flags — never cell metadata — so for dyn-rt **the code string is the metadata carrier**: code cells contain markdown, and dyn-rt directives ride inside it. The nbformat (`.ipynb`) itself is never extended, so any standard jupyter client (VS Code, JupyterLab) can drive these notebooks unchanged.

## Directives

A directive is either an HTML comment or a fenced code block:

````markdown
<!-- dynrt:kernel rust-fn -->
<!-- dynrt:args {"name": "ada"} -->

```dynrt.toml
[section]
key = 1
```
````

`````

- `<!-- dynrt:key value -->` — block or inline; the value is the rest of the line (may contain spaces, may be empty).
- ```` ```dynrt.key ```` — the fenced block's literal is the value (multi-line payloads like JSON/TOML).

Extraction walks the comrak AST (`dyn-rt-comrak-markdown` `PostProcessor` loop) and produces an ordered directive list, folded into an `EntityMap` (last occurrence per key wins). The `dynrt:kernel` directive selects the handler; cells without it go to the default handler.

## The super-kernel

`SuperKernel` implements the jupyter-server `KernelBackend` port with language `markdown`:

1. `execute_request` arrives → parse `code` with comrak → extract directives.
2. Dispatch on `dynrt:kernel` to the registered `DirectiveHandler` (rust-fn, jsonpath-notebook, … plug in here) or the default handler.
3. The handler's `HandlerOutcome` becomes protocol broadcasts: `stream` / `execute_result` / `error` on iopub (suppressed when `silent=true`), plus the `execute_reply` on shell with an incrementing `execution_count`.

`kernel_info_request` is answered by the server from `info()`; `shutdown_request` / `interrupt_request` are handled in-band, per protocol.

## Wiring

```rust
use dyn_rt_super_kernel::adapters::kernel::SuperKernelProvisioner;
use dyn_rt_jupyter_server::adapters::server::inprocess::InProcessServer;

let mut provisioner = SuperKernelProvisioner::new(); // kernel spec "dynrt"
provisioner.register_handler("rust-fn", || Box::new(MyRustFnHandler::new()));
provisioner.set_default_handler(|| Box::new(MyPlainHandler::new()));
let server = InProcessServer::new(Box::new(provisioner));
`````

Then any `dyn-rt-jupyter-client` (or a real jupyter client over a wire adapter) opens a session on a notebook and executes code cells — the markdown directives inside the code drive the handlers.

## Layers

- `src/domain/kernel.rs` — directive model + `DirectiveHandler` port.
- `src/application/kernel/` — directive extraction + `SuperKernel`.
- `src/adapters/kernel.rs` — `SuperKernelProvisioner` (handler factories, one fresh handler set per launched kernel).
