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

## Workflow from the ports and domain

Everything below uses only this module's domain types and ports; adapters (yours, or the `fn` one) plug in behind them. Two flows share one shape: **session boot → channel attach → request frames**.

### 1. Session boot (metadata propagation)

A client opens `report.ipynb` → `SessionManager::create_or_get_session(CreateSessionRequest { path, kernel: { name } })`. A typical impl:

```
ContentsService::get(path, content=true, Notebook)   // the .ipynb document, metadata.dynrt preserved
  → application::session::notebook_metadata(..)       // top-level `metadata` entity
  → KernelManager::start_kernel(name, Some(metadata)) // metadata injected at boot
      → KernelProvisioner::list_specs()               // validate the kernel name
      → KernelProvisioner::launch(name, metadata)     // → Box<dyn KernelBackend>
  → SessionModel { id, path, kernel: KernelModel { execution_state: starting → idle } }
```

### 2. Attaching a client channel

`KernelManager::connect_channels(kernel_id)` → `Box<dyn ChannelConnection>`. In a server adapter this is the `WS /api/kernels/{id}/channels` route; in a browser it is a `MessagePort`; in-memory it is a queue pair. `subscribe(listener)` receives every frame the backend emits, `send(msg, ctx)` submits a request, `close()` detaches the client while the kernel keeps running.

### 3. Executing a cell — the state machine is the provided `KernelBackend::handle_request`

The client sends `execute_request {code, silent, store_history}` on the shell channel:

```
execute_request ──► handle_request(msg, ctx, sink)
                     ├─ iopub  status {execution_state: busy}      (parent_header = request header)
                     ├─ on_execute(msg, ctx, sink)
                     │     ├─ iopub  execute_input {code, execution_count}   (skipped when silent)
                     │     ├─ iopub  stream / display_data / execute_result / error
                     │     └─ shell  execute_reply {status: ok|error, execution_count, ename/evalue/traceback?}
                     └─ iopub  status {execution_state: idle}      (guaranteed, even on error)
```

Every emitted frame goes through the `MessageSink` and fans out to all subscribed connections. `interrupt`/`shutdown` map to `KernelManager::interrupt_kernel`/`restart_kernel`/`shutdown_kernel` → `backend.interrupt()` / `backend.shutdown(restart)`; deleting a session shuts its kernel down.

### 4. The fn backend (in-process — dyn-rt hooks)

With feature `fn`, `adapters::fn_backend::FnBackendKernel` **is** a `KernelBackend`, so flows 1–3 are identical; only `on_execute` differs:

1. Resolve the cell: `ctx.cell_metadata` when the session attached one, else a `code` cell built from `content.code` plus the message's `metadata.dynrt` `{fn, args}` reference (marked `contract: "fn"`).
2. Validate `metadata.dynrt.expose` (notebook ∪ cell ∪ message) against the fn registry — an unknown slug yields an `ExposedFunctionNotFound` error reply.
3. Run the cell through the inner dispatcher (`prepare` → `execute`; hooks begin/output/end are driven inside), map the result entity's nbformat `outputs` onto iopub frames, and reply on shell.

A server/foreign kernel (Boa on a worker thread, Node over stdio, Python via a ZMQ bridge) implements `KernelBackend` directly and never touches notebook-runtime's `Locator`/`KernelDispatcher` — those ports exist only for this in-process fn path. That is why notebook-runtime can be removed later without affecting server kernels: the fn backend's design is fully the jupyter ports above, and its dispatcher internals move into this module when that happens.

Part of [dyn-rt](https://github.com/rogonion/dyn-rt). License: MIT (see LICENSE).
