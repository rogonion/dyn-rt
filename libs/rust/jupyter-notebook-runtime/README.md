# dyn-rt-jupyter-notebook-runtime

The Jupyter server/runtime layer (ADR 0017, role split per ADR 0018) — the evolution of the `notebook-runtime` module (ADR 0011), which is now **absorbed into this module and its folder deleted**. The module is organized around the two seams of a typical Jupyter interaction — **client ↔ server ↔ kernel** — with the wire contract shared by both:

- `domain::wire` + `domain::models` — the universal **wire contract** (Jupyter Messaging Protocol v5.4 frames, nbformat cell/reference keys, `Side` tagging). The extended nbformat metadata (`metadata.dynrt`) flows from the `.ipynb` into the execution engine, so a custom Jupyter server built on these ports lets regular clients (VS Code, JupyterLab, classic notebook) connect unmodified.
- `domain::client` — the **client↔server seam** ports (the requester's life: `ContentsClient`, `SessionClient`, `KernelClient` over a `ClientChannel`).
- `domain::server` — the **hub** (`KernelManager`, `ChannelConnection`, `ContentsService`, `SessionManager`): the server stores the notebook documents and locates cells in them.
- `domain::kernel` — the **server↔kernel seam** (`MessageSink`, `KernelBackend` with the busy/idle state machine as a provided `handle_request`, `KernelProvisioner`), plus the absorbed in-process execution core (`Locator`, `Context`, `KernelDispatcher`, `NotebookCellExecutor`, `NotebookRuntime`) kept for path-notebook/schema.
- `domain::extensions` — vendor protocol extensions that add to the base protocol without modifying it: `kernel_registry` (server-level dynamic kernel registry) and `fn_registry` (kernel-level fn registry).

The ports carry no server-specific types: messages flow through a `MessageSink` (`emit`), client connections through a `ChannelConnection` (`send`/`subscribe`/`close`). A WebSocket/REST/ZMQ transport is a thin adapter over `ComposedChannel` — this crate ships **no server-transport adapters**. Shipped adapters, grouped by what is general vs fn/notebook-specific: `server::composed` (the GENERAL hub) and `client::in_program` (general in-program client) on one side; `kernel::fn_backend` (feature `fn`, the pure fn kernel), `kernel::*` (absorbed execution core), `extensions::kernel_registry`, `server::file_store` (feature `file-store`) on the fn/notebook side; plus `block_on`.

- **Domain**: role folders `client/` / `server/` / `kernel/` / `extensions/` (each with ports + `error.rs` — one `#[non_exhaustive]` enum per port), flattened at `domain::` root so the absorbed core keeps its historical paths (`domain::Locator`, …).
- **Application**: frame factory, session metadata propagation, cell lookup, client-side reply waiting/output save-back, extension dispatch.

## The full pipeline, step by step

Who talks to whom — the boundaries are the two seams; the document and the callables live in different layers:

```
CLIENT (client-face ports)          SERVER (hub ports)                    KERNEL (kernel-face ports)
ContentsClient ──read/save──►  ContentsService: stores the .ipynb docs   (never sees the file)
SessionClient  ──boot───────►  SessionManager: binds path ↔ kernel  ──► KernelProvisioner: list_specs/launch
KernelClient   ──channel────►  KernelManager + ComposedChannel ──────► KernelBackend::handle_request
                               (cell_id → cell_by_id → ctx.cell_metadata;     │  FnRegistry: the callable fns
                                vendor dynrt.* → extensions, not kernel)     ▼
                                                                          execution state (fn registry)
```

1. **Setup (host side)**. Compose the hub: `ComposedServer::new(provisioner, contents).with_extension(kernel_registry)`. `contents` is a `ContentsService` (`InMemoryContents`, or the `file-store` `.ipynb` reader in a real server); `provisioner` launches backends (`launch("dynrt-fn", metadata)` → `FnKernelBackend` with fns registered in-program via `FnRegistry`); the kernel-registry extension makes the launchable kernel set dynamic (no pre-baked kernels). Client: `InProgramClient::over_server(server)` — from here on the client only speaks client-face ports; it never touches a kernel directly.
2. **Authoring**. The notebook document — cells carrying `metadata.dynrt {fn, args}` references and `expose` slug lists — is stored via `ContentsService` (client PUT, or the file store). Contents stores _references and script_, never live closures.
3. **Session boot**. Client: `create_or_get_session({path, kernel: {name}})` → server: `ContentsService::get(path)` → `notebook_metadata(..)` → `KernelManager::start_kernel(name, Some(metadata))` → `KernelProvisioner::launch` → `Box<dyn KernelBackend>` → `SessionModel { path, kernel }`.
4. **Channel attach**. Client: `connect_channels(kernel_id)` → server: `ComposedChannel` (a WS route in a real transport). `subscribe(listener)` gets every frame the kernel emits; `send(msg, ctx)` submits a request; `close()` detaches.
5. **Execute**. Client sends `execute_request {code, cell_id?}` on shell (vanilla sends only `code`; `cell_id` is our extension). Server channel: `cell_id` → `contents.get` → `cell_by_id` → `ctx.cell_metadata`; vendor `dynrt.*` frames are answered by the extensions and never forwarded; else → `backend.handle_request` (provided): `busy` → `on_execute` → outputs → `execute_reply` → `idle`, all `parent_header`-correlated. Kernel (`FnKernelBackend::on_execute`): fn slug + args from `metadata.dynrt` (message or resolved cell), else `code` as slug; `expose` validated against the registry; handler runs; result mapped to iopub `stream`/`execute_result`/`error` frames.
6. **Observe + save-back**. The client sees the stream live on its subscription and awaits the correlated reply (`ReplyWaiter`), merges outputs into its copy (`apply_execution_outputs`), and saves the document via `ContentsClient::save` (PUT contents) — the server/kernel never write outputs into the `.ipynb` themselves.

```rust
use std::rc::Rc;
use dyn_rt::jupyter_notebook_runtime::adapters::client::InProgramClient;
use dyn_rt::jupyter_notebook_runtime::adapters::extensions::{InMemoryKernelRegistry, KernelRegistryExtension};
use dyn_rt::jupyter_notebook_runtime::adapters::kernel::fn_backend::FnKernelBackend;
use dyn_rt::jupyter_notebook_runtime::adapters::server::{ComposedServer, InMemoryContents};
use dyn_rt::jupyter_notebook_runtime::application::message::request;
use dyn_rt::jupyter_notebook_runtime::domain::client::ports::{KernelClient, SessionClient};
use dyn_rt::jupyter_notebook_runtime::domain::extensions::FnRegistry;
use dyn_rt::jupyter_notebook_runtime::domain::models::{CreateSessionRequest, KernelSelection};
use dyn_rt::jupyter_notebook_runtime::domain::wire::*;
use dyn_rt::reflect::entity_map;

// 1. setup: contents (notebook with a callable cell) + fn provisioner + kernel-registry extension
let contents = Rc::new(InMemoryContents::new());
contents.put("report.ipynb", dyn_rt::reflect::box_reflect(entity_map! {
    NB_CELLS => vec![entity_map! {
        CELL_TYPE => "code".to_string(), CELL_ID => "cell-1".to_string(),
        CELL_SOURCE => "add".to_string(),
        CELL_METADATA => entity_map! { DYNRT_METADATA => entity_map! {
            DYNRT_FN => "add".to_string(), DYNRT_ARGS => entity_map! { "a" => 1i64, "b" => 2i64 } } },
    }],
}));
// (provisioner omitted here: launch("dynrt-fn") → FnKernelBackend with register_fn("add", …))
let server = Rc::new(ComposedServer::new(provisioner, contents)
    .with_extension(Rc::new(KernelRegistryExtension::new(registry))));

// 3-6. client over the server hub — never touches the kernel directly
let client = InProgramClient::over_server(server);
let session = client.create_or_get_session(CreateSessionRequest {
    path: "report.ipynb".into(), name: None, session_type: None,
    kernel: KernelSelection { name: "dynrt-fn".into() },
}).await?;
let channel = client.connect_channels(&session.kernel.id).await?;
let req = request(&session.id, MSG_EXECUTE_REQUEST,
    entity_map! { CONTENT_CODE => "add".to_string(), CONTENT_CELL_ID => "cell-1".to_string() },
    JupyterChannel::Shell);
channel.send(req, &ctx).await?; // → busy, execute_input, execute_result, execute_reply, idle
```

## Ports and domain reference

### Client↔server seam (`domain::client`)

`ContentsClient` (`/api/contents`: get/save), `SessionClient` (`/api/sessions`: create_or_get/get/delete), `KernelClient` (`connect_channels` + interrupt/restart/shutdown), `ClientChannel` (`send`/`subscribe`/`close`). `ClientError` per port.

### Server hub (`domain::server`)

`ContentsService` (document storage + checkpoints), `SessionManager` (path↔kernel binding, metadata propagation at boot), `KernelManager` (kernel lifecycle + channel demux), `ChannelConnection` (one client's pipe into a kernel). One `#[non_exhaustive]` error enum per port.

### Server↔kernel seam (`domain::kernel`)

`MessageSink` (the only transport abstraction), `KernelBackend` (provided `handle_request` state machine; `as_any` for in-program downcast to extension ports), `KernelProvisioner` (`list_specs`/`launch`). The absorbed execution core (`Locator`, `KernelDispatcher`, `Context`, `NotebookCellExecutor`, `NotebookRuntime`) lives here for path-notebook/schema — the fn backend no longer uses it.

### Extensions (`domain::extensions`)

`ServerExtension` (the hub accepts a list; `application::extensions::dispatch_extension` offers each shell/control frame before forwarding) with `kernel_registry` (`KernelRegistryProvider`: dynamic register/remove/enable/disable/list, answered as `dynrt.*_kernel_*` frames) and `fn_registry` (kernel-level `FnRegistry`: `register_fn`/`unregister_fn`/`list_fns` — in-program only; wire clients invoke via `metadata.dynrt {fn, args}` and get `RegistrationUnsupported` if they try to register). Vanilla clients never send the vendor msg_types and ignore their replies — the base protocol is extended, never modified.

### The fn kernel (feature `fn`)

`adapters::kernel::fn_backend::FnKernelBackend` — a pure `KernelBackend` whose only state is an fn registry + execution count. `on_execute` resolves the invocation (`metadata.dynrt {fn, args}` from message or server-located cell, else `content.code` as slug), validates `expose`, runs the handler, maps the result onto iopub frames, and replies on shell. Server/foreign kernels (Boa, Node, Python over ZMQ) implement `KernelBackend` directly and never touch the absorbed core.

Part of [dyn-rt](https://github.com/rogonion/dyn-rt). License: MIT (see LICENSE).
