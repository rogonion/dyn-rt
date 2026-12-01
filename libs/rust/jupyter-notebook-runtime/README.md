# dyn-rt-jupyter-notebook-runtime

The Jupyter server/runtime layer (ADR 0017, role split per ADR 0018) — the evolution of the `notebook-runtime` module (ADR 0011), which is now **absorbed into this module and its folder deleted**. The module is organized as a three-role split around the two seams of a typical Jupyter interaction (client ↔ server ↔ kernel):

- `domain::wire` + `domain::models` — the universal **wire contract** (Jupyter Messaging Protocol v5.4 frames, nbformat cell/reference keys, `Side` tagging), shared by both seams. The extended nbformat metadata (`metadata.dynrt`) flows from the `.ipynb` into the execution engine, so a custom Jupyter server built on these ports lets regular clients (VS Code, JupyterLab, classic notebook) connect unmodified.
- `domain::client` — the **client↔server seam** ports (the requester's life: `ContentsClient`, `SessionClient`, `KernelClient` over a `ClientChannel`).
- `domain::server` — the **hub** (`KernelManager`, `ChannelConnection`, `ContentsService`, `SessionManager`): the server stores the notebook documents and locates cells in them.
- `domain::kernel` — the **server↔kernel seam** (`MessageSink`, `KernelBackend` with the busy/idle state machine as a provided `handle_request`, `KernelProvisioner`) **plus the absorbed in-process execution core** (`Locator`, `Context`, `KernelDispatcher`, `NotebookCellExecutor`, the `NotebookRuntime` provider port). The execution unit is a cell inside a notebook `EntityMap`; hooks and path-registry entries are such cells.

The ports carry no server-specific types (the TypeScript spec is the reference): messages flow through a `MessageSink` (`emit`), client connections through a `ChannelConnection` (`send`/`subscribe`/`close`). In-memory, WebSocket, stdio and ZMQ implementations are all adapters behind the same traits — this crate ships **no server-transport adapters**; the shipped adapters are `adapters::client::in_program` (an in-program client), `adapters::kernel::fn_backend` (feature `fn`, bridging an execution-core `KernelDispatcher` such as `FnKernel` into a `KernelBackend` for in-program fn invocation — dyn-rt hooks), and the absorbed execution-core adapters under `adapters::kernel` (`fn_kernel`/`fn_locator`/`contexts`/`runtimes`/`hooks`/`keys`/`kind`/`run`) plus `adapters::server::{locators, nbformat}` (feature `file-store`, raw `.ipynb` reading + official nbformat v4 schema validation).

- **Domain**: `wire.rs`, `models.rs`, and the role folders `client/` / `server/` / `kernel/` / `extensions/` (each with `ports.rs`-style files + `error.rs` — one `#[non_exhaustive]` enum per port). The role contents are also flattened at `domain::` root, so the absorbed core keeps its historical paths (`domain::Locator`, `domain::KernelDispatcher`, `domain::LocatorError`, …).
- **Application**: message/header factory (std-only msg ids + ISO 8601 dates), session metadata propagation (`metadata.dynrt.expose` resolution), notebook cell lookup, client-side reply waiting and output application, extension dispatch (`extensions::dispatch_extension`).
- **Adapters**: `block_on` (std-only future driver), `client::in_program` (general in-program client: direct-backend or over a `ComposedServer`), `server::composed` (the GENERAL transport-agnostic hub: `ComposedServer` + `InMemoryContents` + `ComposedChannel` — accepts any provisioner/contents/extensions), `kernel::fn_backend` (feature `fn`, the pure fn kernel), `kernel::*` (absorbed execution-core adapters), `extensions::kernel_registry`, `server::file_store` (feature `file-store`; fn/notebook-file-specific `.ipynb` reading + schema validation).

```rust
use std::rc::Rc;
use dyn_rt::jupyter_notebook_runtime::adapters::kernel::fn_backend::FnKernelBackend;
use dyn_rt::jupyter_notebook_runtime::application::message::request;
use dyn_rt::jupyter_notebook_runtime::domain::extensions::FnRegistry;
use dyn_rt::jupyter_notebook_runtime::domain::kernel::KernelBackend;
use dyn_rt::jupyter_notebook_runtime::domain::wire::*;

let backend = FnKernelBackend::new();
// in-program registration door (a wire client can only invoke):
backend.register_fn("add", vec!["a".into(), "b".into()], Rc::new(|args| {
    Ok(dyn_rt::reflect::entity_map! { "value" => args.get_i64("a").unwrap_or(0) + args.get_i64("b").unwrap_or(0) })
})).unwrap();
// wire invocation door: execute_request + metadata.dynrt {fn, args}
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

The client sends `execute_request {code, silent, store_history}` on the shell channel. A vanilla Jupyter server stores the notebook itself (ContentsService) and receives only `code` — no cell reference — so our extension is `content.cell_id` plus the server-side cell lookup into `ExecutionContext.cell_metadata`; the client saves outputs back into the notebook document (PUT contents).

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

### 4. The fn kernel (in-process — dyn-rt hooks)

With feature `fn`, `adapters::kernel::fn_backend::FnKernelBackend` **is** a `KernelBackend` whose only state is an fn registry — a pure kernel, no `Locator`/`KernelDispatcher`/`NotebookRuntime` (the client↔server↔kernel ports express what those did; the absorbed execution core under `domain::kernel` remains only for path-notebook/schema). Flows 1–3 are identical; only `on_execute` differs:

1. Resolve the invocation: `metadata.dynrt {fn, args}` from the message (or from `ctx.cell_metadata` when the request carried `content.cell_id`), else `content.code` naming a registered slug.
2. Validate `metadata.dynrt.expose` (notebook ∪ cell ∪ message) against the registry — an unknown slug yields an `ExposedFunctionNotFound` error reply.
3. Run the handler with the args entity, map the result's nbformat `outputs` (or a bare result entity → `execute_result` with `text/plain` = its stable string) onto iopub frames, and reply on shell.

Two doors reach the same registry: **in-program** — hold the backend (or downcast `Box<dyn KernelBackend>` via `as_any`) and call `FnRegistry::register_fn` (`domain::extensions::fn_registry`); **wire** — a vanilla client (VS Code) can only _invoke_ (`metadata.dynrt.fn` + args); registration of native fns over the wire is refused explicitly (`RegistrationUnsupported`), because code text cannot carry a closure.

### 5. Vendor extensions (`domain::extensions`, ADR 0018)

A fourth role-level folder next to `client`/`server`/`kernel` holds the protocol extensions — additions that never modify the base protocol (vanilla clients never send the `dynrt.*` msg_types and ignore their replies):

- `kernel_registry` — the server-level dynamic kernel registry: `KernelRegistryProvider` port (register/remove/enable/disable/list specs) + `adapters::extensions::{InMemoryKernelRegistry, KernelRegistryExtension}` answering the `dynrt.*_kernel_*` frames. A server adapter registers the extension and calls `application::extensions::dispatch_extension` before forwarding a shell/control frame to a kernel — so the server does not need to come pre-baked with kernels.
- `fn_registry` — the kernel-level `FnRegistry` port (see above).

A server/foreign kernel (Boa on a worker thread, Node over stdio, Python via a ZMQ bridge) implements `KernelBackend` directly and never touches the absorbed execution core.

### 6. The general composed server (`adapters::server::composed`)

`ComposedServer` is the GENERAL hub — not in-memory-specific and not transport-specific: it implements `KernelManager` + `SessionManager` (+ `ContentsService` by delegation) over three seams: a `KernelProvisioner` (launches backends), a `ContentsService` (`InMemoryContents` is the default), and a list of `ServerExtension`s (e.g. the kernel registry) that get first refusal on vendor `dynrt.*` frames. Per frame, a `ComposedChannel` (what a WS/REST/ZMQ transport wraps thinly) runs: locate the cell (`content.cell_id` → `cell_by_id` in the stored document) → vendor extension frames answered by the extensions, never forwarded → everything else to `KernelBackend::handle_request`, with all emitted frames broadcast to every subscribed channel of that kernel. The in-program client speaks to it in full-pipeline mode via `InProgramClient::over_server(server)`, so tests exercise the whole client↔server↔kernel path in one process.

Part of [dyn-rt](https://github.com/rogonion/dyn-rt). License: MIT (see LICENSE).
