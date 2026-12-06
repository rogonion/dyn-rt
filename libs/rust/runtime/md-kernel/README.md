# dyn-rt-md-kernel

The dyn-rt kernel backend of the jupyter-server runtime (ADR 0018/0019): a **markdown kernel** that is also an **internal kernel registry/router**. The Jupyter Messaging Protocol passes a kernel only `code` + `cell_id` + execution flags — never cell metadata — so for dyn-rt **the code string is the metadata carrier**: code cells contain markdown, and dyn-rt directives ride inside it. The nbformat (`.ipynb`) itself is never extended, so any standard jupyter client (VS Code, JupyterLab) can drive these notebooks unchanged.

## Directive syntax

````text
```toml dynrt.md-kernel.config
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

- Fenced blocks are tagged in their **info string**: ` ```toml dynrt.<key> ` (space form) or url-like ` ```toml?dynrt=<key> `. The first token is the format (`toml` primary; `json`/`yaml` secondary via crate features), the block literal is the payload. A plain ` ```toml ` block is ordinary code. The info-string tag is the true determiner — `<!--dynrt-directive-->` / `<!--dynrt-kernel-request-->` HTML comments are optional annotations only.
- The **first** `dynrt.md-kernel.config` block is the kernel configuration (`name`, `tags`, `capabilities`) — first-come-first-serve, only that one is processed; later same-tag blocks are ignored. It is the only part the md-kernel parses.
- The routed handler receives the **entire markdown code as-is** — the parsed comrak AST root plus the raw `code` string — and interprets the instruction blocks.

## Routing

Registered `DirectiveHandler`s declare `name()` / `tags()` / `capabilities()`. A cell's kernel request routes: exact `name` match → first registration containing the request's tags in declared order → likewise for capabilities → the default handler → `NoHandler` error. The routed handler receives the parsed comrak **AST root**, the directive `EntityMap` (parsed `kernel` config tree + every instruction payload under its full key), the `ExecuteRequest`, and the `ExecutionContext`. Backend semantics (e.g. `fn_name`, `[arguments.*]`, `type = "invocation"`) are interpreted only by the handler — the md-kernel never looks at them.

Handler outcomes become the protocol broadcasts: `stream` / `execute_result` / `error` on iopub (suppressed when `silent=true`) plus `execute_reply` on shell with an incrementing `execution_count`. `kernel_info_request` is answered by the server from `info()` (language `markdown`).

## Wiring

```rust
use dyn_rt_md_kernel::adapters::kernel::MdKernelProvisioner;
use dyn_rt_jupyter_server::adapters::server::inprocess::InProcessServer;

let mut provisioner = MdKernelProvisioner::new(); // kernel spec "dynrt"
provisioner.register_handler(|| Box::new(RustFnHandler::new())); // your DirectiveHandler
provisioner.set_default_handler(|| Box::new(PlainHandler::new()));
let server = InProcessServer::new(Box::new(provisioner));
```

Then any `dyn-rt-jupyter-client` (or a real jupyter client over a wire adapter) opens a session on a notebook and executes code cells — the markdown directives inside the code drive the handlers.

## Layers

- `src/domain/kernel.rs` — directive model + `DirectiveHandler` port.
- `src/application/kernel/` — directive extraction (comrak `PostProcessor`) + `MdKernel`; kernel config parsing via `dyn-rt-reflect`'s deser helpers (`adapters::extensions::deser`, features `toml`/`yaml`/`json`).
- `src/adapters/kernel.rs` — `MdKernelProvisioner` (handler factories, one fresh handler set per launched kernel).
