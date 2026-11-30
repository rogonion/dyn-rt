# dyn-rt-jupyter-notebook-runtime

The Jupyter server/runtime layer (ADR 0017) — an evolution of the `notebook-runtime` module (ADR 0011). Where notebook-runtime is the in-process execution core (Locator → KernelDispatcher → cell execution), this module adds the **Jupyter Messaging Protocol (v5.4) wire types** and the **transport-agnostic server ports**, so a custom Jupyter server can be built such that regular clients (VS Code, JupyterLab, classic notebook) connect unmodified, while the extended nbformat metadata (`metadata.dynrt`) flows from the `.ipynb` into the execution engine.

The ports carry no server-specific types (the TypeScript spec is the reference): messages flow through a `MessageSink` (`emit`), client connections through a `ChannelConnection` (`send`/`subscribe`/`close`). In-memory, WebSocket, stdio and ZMQ implementations are all adapters behind the same traits — this crate ships **no server adapters**; the only adapter shipped is the `fn` backend (feature `jupyter-notebook-runtime-fn` at the façade) bridging a notebook-runtime `KernelDispatcher` (e.g. `FnKernel`) into a `KernelBackend` for in-program fn invocation (dyn-rt hooks).

- **Domain**: `wire.rs` (`JupyterMessage`/`JupyterHeader`/`JupyterChannel`, msg_type/content keys, `PROTOCOL_VERSION`), `models.rs` (`KernelInfo`/`KernelSpec`/`KernelModel`, `ContentModel`/`Checkpoint`, `SessionModel`/requests, `ExecutionContext`), `ports.rs` (`KernelBackend` with the busy/idle + parent_header state machine as a provided `handle_request`, `KernelProvisioner`, `KernelManager`, `ContentsService`, `SessionManager`), `error.rs` (one `#[non_exhaustive]` enum per port).
- **Application**: message/header factory (std-only msg ids + ISO 8601 dates), session metadata propagation (`metadata.dynrt.expose` resolution).
- **Adapters**: `fn_backend` (feature `fn`).

```rust
use std::rc::Rc;
use dyn_rt::jupyter_notebook_runtime::adapters::fn_backend::FnBackendKernel;
use dyn_rt::jupyter_notebook_runtime::application::message::request;
use dyn_rt::jupyter_notebook_runtime::domain::ports::KernelBackend;
use dyn_rt::jupyter_notebook_runtime::domain::wire::*;
use dyn_rt::notebook_runtime::adapters::kernels::fn_kernel::FnKernel;
use dyn_rt::notebook_runtime::adapters::runtimes::handler;

let kernel = Rc::new(FnKernel::new().register("add", &["a", "b"], handler(|_ctx, args| {
    Ok(dyn_rt::reflect::entity_map! { "value" => args.get_i64("a").unwrap_or(0) + args.get_i64("b").unwrap_or(0) })
})));
let backend = FnBackendKernel::new(kernel);
let req = request("sess-1", MSG_EXECUTE_REQUEST, dyn_rt::reflect::entity_map! { CONTENT_CODE => "add".to_string() }, JupyterChannel::Shell);
// backend.handle_request(req, &ctx, &sink) → busy, execute_input, execute_result, execute_reply, idle
```

Part of [dyn-rt](https://github.com/rogonion/dyn-rt). License: MIT (see LICENSE).
