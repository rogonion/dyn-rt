# dyn-rt-jupyter-server

The default composed jupyter server (ADR 0019): an **async-first** implementation
of the jupyter server surface, typed over `dyn-rt-jupyter-protocol` wire messages
(ADR 0025). Port methods that do work return futures, so a wire/remote adapter
implements the same ports as the in-process default — local and remote servers
share one contract. The crate never depends on an executor: futures are values
the caller polls (tokio appears only in tests/examples as the driver). Clients (VS Code, JupyterLab, our own
`dyn-rt-jupyter-client`) only ever speak the wire protocol; all dyn-rt
interpretation happens inside kernels.

Features:

- five **async** **port roles** in the domain (ADR 0019/0025): `KernelBackend`, `KernelProvisioner`, `KernelManager`, `ContentsService`, `SessionManager`
- plain-data **model shapes** mirroring the `/api/*` resources: `KernelSpec`, `KernelModel`, `KernelInfo`, `SessionModel`, `ContentModel`, `Checkpoint`, …
- **default in-process implementations**: `InMemoryContentsService` (a dumb notebook store — never interprets cells), `DefaultKernelManager` (registry + provisioner + channel listeners + busy→outputs→idle→reply dispatch), `DefaultSessionManager` (binds a notebook path to a kernel via its kernelspec)
- the composed **`DefaultJupyterServer`** adapter wiring contents + kernels + sessions together
- one closed `ServerError` enum (`#[non_exhaustive]`) with an `Adapter` variant for chained causes

Use cases:

- the server half of every dyn-rt notebook session: save a `.ipynb`, create a session, connect a channel, dispatch `execute_request`
- the anchor for kernel proxying: `DefaultKernelManager::dispatch_by_name` routes to any registered kernel exactly like a session-bound one (used by the md-uri-router-kernel)
- the base a wire/remote adapter implements without touching the domain (ADR 0002/0025)

## What it means to be a JupyterServer

A jupyter server is not one object — it is **five cooperating sub-systems** (the
async port roles of ADR 0019/0025), bundled by **one composite port** (ADR 0024).
The kernel itself is a sixth port (`KernelBackend`) that the provisioner
launches and the manager drives:

```
Server  (composite port: what it means to BE a server)
├── KernelProvisioner    /api/kernelspecs + POST /api/kernels
├── KernelManager        /api/kernels + WS /api/kernels/{id}/channels
├── SessionManager       /api/sessions
└── ContentsService      /api/contents/*
KernelBackend            the running kernel engine (launched BY the provisioner,
                         driven BY the manager — lives in the kernel crates)
```

Each sub-system, what it does, and where its full example lives:

### 1. `KernelProvisioner` — what kernels exist, and how to start one

- backs `/api/kernelspecs` (`list_specs`) and `POST /api/kernels` (`launch`)
- does: holds the kernelspec registry; `launch(name, notebook_metadata)` returns a
  fresh `Box<dyn KernelBackend>`. `KernelSpec.metadata` carries extension
  capabilities (e.g. the `uri_patterns` a router kernel declares).
- full example: the `Server` composite port example below (a minimal `EchoProvisioner`).

### 2. `KernelManager` — the running-kernel registry + channels + dispatch

- backs `/api/kernels` and `WS /api/kernels/{id}/channels`
- does: `start_kernel` / `get_kernel` / `list_kernels` / `interrupt_kernel` /
  `restart_kernel` / `shutdown_kernel`; `connect_channels` hands out a
  `KernelChannelBus` (client→kernel inbox + broadcast stream); `dispatch` runs one
  message through a kernel with `status:busy` → outputs → `status:idle` wrapping,
  and answers `kernel_info_request` from static info without invoking the backend.
- behavior notes: the kernel is checked OUT of the registry while its backend runs,
  so a proxying backend can re-enter the manager without deadlocking;
  `kernel_id_for_name` is start-or-get (and starts a FRESH instance when the named
  kernel is checked out — the middleware re-entrancy rule, ADR 0022);
  `dispatch_by_name` is the server-side half of kernel proxying.
- full example: [`src/adapters/server/kernel_manager.rs`](#srcadaptersserverkernel_managerrs)

### 3. `SessionManager` — bind a notebook path to a running kernel

- backs `/api/sessions`
- does: `create_or_get` fetches the notebook via the contents service, resolves the
  kernel name (explicit request arg → notebook kernelspec metadata →
  `DEFAULT_KERNEL_NAME`), starts the kernel through the manager, and indexes the
  session by path so the same path returns the same session; `update` / `delete`
  (delete also shuts the kernel down).
- full example: [`src/adapters/server/sessions.rs`](#srcadaptersserversessionsrs)

### 4. `ContentsService` — the dumb content store

- backs `/api/contents/*`
- does: `get` / `save` / `create_untitled` / `rename` / `delete` /
  `create_checkpoint` / `restore_checkpoint` over `ContentModel`. It stores and
  passes notebooks OPAQUELY — it never interprets cells (ADR 0018).
- full example: [`src/adapters/server/contents.rs`](#srcadaptersservercontentsrs)

### 5. `Server` — the composite port that bundles 1–4

- `trait Server: KernelProvisioner + KernelManager + SessionManager + ContentsService`
- does: composed default methods over the parts — `open_notebook_session(path,
kernel_name)` (contents → session flow), `handle(kernel_id, msg, ctx)` (dispatch),
  `connect(kernel_id)` (channel). Any type implementing the five role ports gets
  these free with `impl Server for X {}` — that is the whole point: a future ZMQ/WS
  server implements the same ports and is a full server.
- full example: the `Server` port example in
  [`src/domain/server/ports.rs`](#srcdomainserverportsrs) (below), and the step-by-step
  at the end of this README.

### 6. `KernelBackend` — the kernel engine (not part of `Server`)

- methods: `info()`, `handle(request, ctx) -> KernelReply { reply, broadcasts }`,
  `interrupt()`, `shutdown(restart)`
- lives in the kernel crates (md-uri-router-kernel, fn-kernel, key-router-kernel);
  the provisioner launches it, the manager drives it. The `KernelReply.broadcasts`
  are the ordered iopub messages (status/outputs); `reply` is the shell/control one.

## Contents

- [What it means to be a JupyterServer](#what-it-means-to-be-a-jupyterserver)
- [Setting up a server, step by step](#setting-up-a-server-step-by-step)
- **domain**
  - [`src/domain/server/models.rs`](#srcdomainservermodelsrs) — REST/WS model shapes
  - [`src/domain/server/ports.rs`](#srcdomainserverportsrs) — the five role ports + the composite `Server` port + `ExecutionContext` / `KernelReply` / `KernelChannelBus`
- **adapters** (the DEFAULT adapters, ADR 0024)
  - [`src/adapters/server/default_server.rs`](#srcadaptersserverdefault_serverrs) — the composed `DefaultJupyterServer` (implements all five role ports + the composite `Server`)
  - [`src/adapters/server/contents.rs`](#srcadaptersservercontentsrs) — `InMemoryContentsService` + `empty_notebook`
  - [`src/adapters/server/kernel_manager.rs`](#srcadaptersserverkernel_managerrs) — `DefaultKernelManager` + `ActiveKernel`
  - [`src/adapters/server/sessions.rs`](#srcadaptersserversessionsrs) — `DefaultSessionManager` + `DEFAULT_KERNEL_NAME`
  - [`src/adapters/server/dispatch.rs`](#srcadaptersserverdispatchrs) — status/reply envelope builders + `execute_request_of`
- **application** — none: the use cases are the composite `Server` port's default methods (in `src/domain/server/ports.rs`)
- [`src/error.rs`](#srcerrorrs) — `ServerError` (variant brief + example)

## `src/domain/server/models.rs`

Plain-data model shapes mirroring the jupyter server REST/WS resources. They
are serializable through the protocol crate's wire adapters later.

### `LanguageInfo`, `KernelInfo`

- represent: static kernel metadata reported in `kernel_info_reply`
- purpose: protocol fidelity for `kernel_info_request`, answered by the server from `KernelBackend::info()` without invoking the backend

### `KernelSpec`, `KernelModel`

- represent: a kernelspec entry (`GET /api/kernelspecs`) vs. a running kernel (`/api/kernels`)
- purpose: `KernelSpec.metadata: EntityMap` carries extension capabilities (e.g. directive URIs a kernel declares)

### `SessionModel`, `CreateSessionRequest`, `PatchSessionRequest`

- represent: a client session bound to a notebook path + kernel, and the create/patch bodies
- purpose: `CreateSessionRequest.notebook_metadata` overrides the notebook's own metadata when present

### `Content`, `ContentModel`, `Checkpoint`

- represent: stored content — `Content::Notebook(Notebook)` (an opaque pure-JSON tree), `Content::Text`, `Content::Directory` — plus its model and a checkpoint
- purpose: the contents service stores and passes these opaquely; it never interprets cells (ADR 0018)

#### example(s)

```rust
use dyn_rt_jupyter_server::{Content, ContentModel, KernelSpec};
use dyn_rt_reflect::EntityMap;

let spec = KernelSpec {
    name: "dynrt".to_string(),
    display_name: "dyn-rt (markdown router)".to_string(),
    language: "markdown".to_string(),
    metadata: EntityMap::new(),
};
assert_eq!(spec.name, "dynrt");

let model = ContentModel {
    path: "notes.txt".to_string(),
    content: Content::Text("hello".to_string()),
    created: "2024-01-01T00:00:00Z".to_string(),
    last_modified: "2024-01-02T00:00:00Z".to_string(),
};
assert_eq!(model.path, "notes.txt");
```

## `src/domain/server/ports.rs`

The five async port roles (ADR 0019/0025) — the seam every runtime module overrides — plus the per-request context/reply/channel shapes. All work methods are `async` (`#[async_trait(?Send)]`; `?Send` because `Box<dyn Reflect>` is not `Send` yet — tightening to `Send` later unlocks workers/threads). A wire/remote adapter implements the same ports later.

### `KernelBackend` (port)

- represents: a running kernel's execution engine (one impl per language strategy)
- methods: `info()` (static, sync), `async handle(request, ctx) -> KernelReply`, `async interrupt()`, `async shutdown(restart)`

### `KernelProvisioner` (port)

- represents: kernel discovery + instantiation (backs `/api/kernelspecs` and `POST /api/kernels`)
- methods: `list_specs()` (sync), `async launch(kernel_name, notebook_metadata) -> Box<dyn KernelBackend>`

### `KernelManager` (port)

- represents: the registry of running kernels + their WS channels (`/api/kernels` + `/api/kernels/{id}/channels`)
- methods (all async): `start_kernel`, `get_kernel`, `list_kernels`, `interrupt_kernel`, `restart_kernel`, `shutdown_kernel`, `connect_channels -> KernelChannelBus`; plus `provisioner()` (sync accessor), `send_request`, `poll_inbox`, and default `kernel_id_for_name` / `dispatch_by_name`

### `ContentsService` (port)

- represents: the dumb store of notebook/file content (`/api/contents/*`)
- methods (all async): `get(path, content: bool)`, `save`, `create_untitled`, `rename`, `delete`, `create_checkpoint`, `restore_checkpoint`

### `SessionManager` (port)

- represents: `/api/sessions` — binds a notebook path to a running kernel
- methods (all async): `create_or_get`, `get`, `list`, `update`, `delete`

### `Server` (composite port, ADR 0024)

- represents: what it means to BE a jupyter server — `Server: KernelProvisioner + KernelManager + SessionManager + ContentsService`. The five role ports stay separate; this trait only bundles them, so any server (in-process today, ZMQ/WS later) is one `impl Server for X {}` away
- default methods (async): `open_notebook_session(path, kernel_name)` (contents → session flow), `handle(kernel_id, msg, ctx)` (dispatch + busy/idle + broadcasts), `connect(kernel_id)`
- `KernelManager::dispatch` is part of the role port (moved up from the default adapter)

#### example(s)

```rust
use dyn_rt_jupyter_protocol::application::execute_request;
use dyn_rt_jupyter_server::adapters::server::DefaultJupyterServer;
use dyn_rt_jupyter_server::domain::server::{
    Content, ContentModel, ExecutionContext, KernelBackend, KernelInfo, KernelProvisioner,
    KernelReply, KernelSpec, LanguageInfo, Server,
};
use dyn_rt_jupyter_server::error::ServerError;
use dyn_rt_reflect::{EntityMap, entity_map};

// a minimal provisioner: one spec "echo", launching a kernel that replies ok
struct EchoProvisioner;
#[async_trait::async_trait(?Send)]
impl KernelProvisioner for EchoProvisioner {
    fn list_specs(&self) -> Result<Vec<KernelSpec>, ServerError> {
        Ok(vec![KernelSpec {
            name: "echo".to_string(),
            display_name: "echo".to_string(),
            language: "echo".to_string(),
            metadata: EntityMap::new(),
        }])
    }
    async fn launch(
        &self,
        kernel_name: &str,
        _nb: Option<EntityMap>,
    ) -> Result<Box<dyn KernelBackend>, ServerError> {
        struct Echo;
        #[async_trait::async_trait(?Send)]
impl KernelBackend for Echo {
            fn info(&self) -> KernelInfo {
                KernelInfo {
                    protocol_version: "5.4".to_string(),
                    implementation: "echo".to_string(),
                    language_info: LanguageInfo {
                        name: "echo".to_string(),
                        version: "0".to_string(),
                        mimetype: "text/plain".to_string(),
                        file_extension: ".txt".to_string(),
                    },
                    banner: "echo".to_string(),
                }
            }
            async fn handle(
                &mut self,
                req: &dyn_rt_jupyter_protocol::domain::Message,
                _ctx: &ExecutionContext,
            ) -> Result<KernelReply, ServerError> {
                use dyn_rt_jupyter_protocol::application::reply_envelope;
                use dyn_rt_jupyter_protocol::domain::{Channel, msg};
                use dyn_rt_reflect::box_reflect;
                Ok(KernelReply {
                    reply: Some(dyn_rt_jupyter_protocol::domain::Message {
                        envelope: reply_envelope(
                            &req.envelope,
                            msg::EXECUTE_REPLY,
                            box_reflect(entity_map! { "status" => "ok".to_string() }),
                        ),
                        channel: Channel::Shell,
                    }),
                    broadcasts: Vec::new(),
                })
            }
            async fn interrupt(&mut self) -> Result<(), ServerError> {
                Ok(())
            }
            async fn shutdown(&mut self, _restart: bool) -> Result<(), ServerError> {
                Ok(())
            }
        }
        if kernel_name == "echo" {
            Ok(Box::new(Echo))
        } else {
            Err(ServerError::UnknownKernel {
                name: kernel_name.to_string(),
            })
        }
    }
}

// any S: Server gets the composed flows — here the default in-process one
async fn drive<S: Server>(server: &S) -> String {
    server
        .save(
            "demo.ipynb",
            ContentModel {
                path: String::new(),
                content: Content::Notebook(dyn_rt_jupyter_server::empty_notebook()),
                created: String::new(),
                last_modified: String::new(),
            },
        ).await
        .unwrap();
    let session = server.open_notebook_session("demo.ipynb", Some("echo".to_string())).await.unwrap();
    let reply = server
        .handle(
            &session.kernel.id,
            execute_request("# hi", "cell-1", "s1", "tester"),
            &ExecutionContext::default(),
        ).await
        .unwrap();
    format!(
        "{}|{}",
        session.kernel.name,
        reply.reply.map(|r| r.envelope.header.msg_type).unwrap_or_default()
    )
}

let server = DefaultJupyterServer::new(Box::new(EchoProvisioner));
assert_eq!(drive(&server).await, "echo|execute_reply");
```

### `ExecutionContext`, `KernelReply`, `KernelChannelBus`

- represent: per-session execution context handed to kernels; what a kernel produces per request (optional shell reply + ordered iopub broadcasts); the two ends of a client↔kernel channel (std mpsc pair)
- purpose: the dyn-rt core never requires the metadata fields — the code string is the carrier (ADR 0018) — but they exist for protocol fidelity

#### example(s)

```rust
use dyn_rt_jupyter_server::{ExecutionContext, KernelReply};

let ctx = ExecutionContext {
    session_id: "sess-1".to_string(),
    ..Default::default()
};
assert_eq!(ctx.session_id, "sess-1");
assert!(ctx.notebook_metadata.is_none());

let reply = KernelReply::default();
assert!(reply.reply.is_none());
assert!(reply.broadcasts.is_empty());
```

## `src/adapters/server/default_server.rs`

The composed default server: contents store + kernel manager + session manager wired together. The port impls are `#[async_trait(?Send)]` — `Box<dyn Reflect>` is not `Send`, so the shared stores stay `Arc<Mutex<..>>` within one thread for now (ADR 0025); the sync internals are simply wrapped in ready futures.

### `DefaultJupyterServer`

- represents: the whole in-process server, created with a provisioner that knows the available kernels (e.g. one that launches the md-uri-router-kernel for `dynrt`)
- fields: `contents: InMemoryContentsService`, `kernels: DefaultKernelManager`, `sessions: DefaultSessionManager<..>` (all `Clone`, sharing the same stores)
- methods: `new(provisioner)`, `async handle_message(kernel_id, msg, ctx) -> KernelReply`, `async connect(kernel_id) -> KernelChannelBus`

#### usage

Save a notebook into `contents`, create a session (which starts the kernel via the kernelspec), connect a channel, and dispatch requests with `handle_message` — busy/idle wrapping and iopub broadcasts happen inside.

#### example(s)

```rust
use dyn_rt_jupyter_protocol::application::execute_request;
use dyn_rt_jupyter_protocol::domain::msg;
use dyn_rt_jupyter_server::adapters::server::default_server::DefaultJupyterServer;
use dyn_rt_jupyter_server::{
    Content, ContentModel, ContentsService, CreateSessionRequest, ExecutionContext, KernelBackend,
    KernelInfo, KernelManager, KernelProvisioner, KernelReply, KernelSpec, LanguageInfo,
    ServerError, SessionManager, empty_notebook, shell_reply,
};
use dyn_rt_reflect::{EntityMap, entity_map};
use dyn_rt_jupyter_protocol::domain::{Message, PROTOCOL_VERSION};

struct EchoKernel;
#[async_trait::async_trait(?Send)]
impl KernelBackend for EchoKernel {
    fn info(&self) -> KernelInfo {
        KernelInfo {
            protocol_version: PROTOCOL_VERSION.to_string(),
            implementation: "echo".to_string(),
            language_info: LanguageInfo {
                name: "markdown".to_string(),
                version: "1".to_string(),
                mimetype: "text/markdown".to_string(),
                file_extension: ".md".to_string(),
            },
            banner: "echo".to_string(),
        }
    }
    async fn handle(&mut self, request: &Message, _ctx: &ExecutionContext) -> Result<KernelReply, ServerError> {
        Ok(KernelReply {
            reply: Some(shell_reply(
                request,
                msg::EXECUTE_REPLY,
                entity_map! { "status" => "ok".to_string() },
            )),
            broadcasts: Vec::new(),
        })
    }
    async fn interrupt(&mut self) -> Result<(), ServerError> { Ok(()) }
    async fn shutdown(&mut self, _restart: bool) -> Result<(), ServerError> { Ok(()) }
}

struct EchoProvisioner;
#[async_trait::async_trait(?Send)]
impl KernelProvisioner for EchoProvisioner {
    fn list_specs(&self) -> Result<Vec<KernelSpec>, ServerError> {
        Ok(vec![KernelSpec {
            name: "dynrt".to_string(),
            display_name: "dyn-rt".to_string(),
            language: "markdown".to_string(),
            metadata: EntityMap::new(),
        }])
    }
    async fn launch(&self, name: &str, _md: Option<EntityMap>) -> Result<Box<dyn KernelBackend>, ServerError> {
        if name == "dynrt" {
            Ok(Box::new(EchoKernel))
        } else {
            Err(ServerError::UnknownKernel { name: name.to_string() })
        }
    }
}

let server = DefaultJupyterServer::new(Box::new(EchoProvisioner));
server
    .contents
    .save(
        "demo.ipynb",
        ContentModel {
            path: String::new(),
            content: Content::Notebook(empty_notebook()),
            created: String::new(),
            last_modified: String::new(),
        },
    ).await
    .unwrap();
let session = server
    .sessions
    .create_or_get(CreateSessionRequest {
        path: "demo.ipynb".to_string(),
        kernel_name: None,
        notebook_metadata: None,
    }).await
    .unwrap();
let kernel_id = session.kernel.id.clone();

// connect a client channel, then execute through the server
let bus = server.connect(&kernel_id).await.unwrap();
let reply = server
    .handle_message(
        &kernel_id,
        execute_request("hello", "cell-1", &session.id, "tester"),
        &ExecutionContext {
            session_id: session.id.clone(),
            ..Default::default()
        },
    ).await
    .unwrap();
assert_eq!(reply.reply.unwrap().envelope.header.msg_type, msg::EXECUTE_REPLY);
// the channel saw status:busy then status:idle (iopub)
let busy = bus.outgoing_rx.try_recv().unwrap();
let idle = bus.outgoing_rx.try_recv().unwrap();
assert_eq!(busy.envelope.header.msg_type, msg::STATUS);
assert_eq!(idle.envelope.header.msg_type, msg::STATUS);
// the kernel manager tracks it as a running kernel
assert_eq!(server.kernels.list_kernels().await.unwrap().len(), 1);
```

## `src/adapters/server/contents.rs`

The default in-process `ContentsService`: an in-memory store of notebook/file content plus checkpoint snapshots. `Clone` shares the same store (Arc inside).

### `InMemoryContentsService`

- represents: paths → `ContentModel`, plus per-path checkpoint lists
- behavior notes: `save` stamps `path`/`created`/`last_modified`; `get(path, content=false)` returns a shallow model with blanked content; missing paths raise `ServerError::NotFound`

### `empty_notebook`

- represents: a fresh empty nbformat v4 `Notebook` (pure-JSON `EntityMap` tree)
- purpose: the default content of `create_untitled(.., Some("ipynb"), Some("notebook"))`

#### example(s)

```rust
use dyn_rt_jupyter_server::{
    Content, ContentModel, ContentsService, InMemoryContentsService, empty_notebook,
};

fn text_model(body: &str) -> ContentModel {
    ContentModel {
        path: String::new(), // save() stamps the real path
        content: Content::Text(body.to_string()),
        created: String::new(),
        last_modified: String::new(),
    }
}

let contents = InMemoryContentsService::new();
contents.save("a.txt", text_model("v1")).await.unwrap();

// full get returns the content
let got = contents.get("a.txt", true).await.unwrap();
assert_eq!(got.path, "a.txt");
match &got.content {
    Content::Text(t) => assert_eq!(t, "v1"),
    _ => panic!("expected text"),
}
// shallow get blanks the content but keeps the entry
let shallow = contents.get("a.txt", false).await.unwrap();
match &shallow.content {
    Content::Text(t) => assert!(t.is_empty()),
    _ => panic!("expected text"),
}

// checkpoints snapshot and restore
let cp = contents.create_checkpoint("a.txt").await.unwrap();
contents.save("a.txt", text_model("v2")).await.unwrap();
contents.restore_checkpoint("a.txt", &cp.id).await.unwrap();
match &contents.get("a.txt", true).await.unwrap().content {
    Content::Text(t) => assert_eq!(t, "v1"),
    _ => panic!("expected text"),
}

contents.delete("a.txt").await.unwrap();
assert!(contents.get("a.txt", true).await.is_err());

// empty_notebook: a valid empty nbformat v4 document
let nb = empty_notebook();
assert_eq!(nb.cells().unwrap().len(), 0);
```

## `src/adapters/server/kernel_manager.rs`

The default in-process `KernelManager`: a registry of running kernels backed by a provisioner, with per-kernel channel listeners. The kernel is taken OUT of the registry while its backend runs, so a backend that re-enters the manager (e.g. a proxying router kernel) cannot deadlock.

### `DefaultKernelManager`

- represents: running kernels (`ActiveKernel`: model + backend + inbox channel + broadcast listeners) and the spec-name → kernel-id index
- `Clone` shares the registry (Arc inside)
- the `KernelManager` port carries the inbox + proxying ops: required `provisioner()`, `send_request` (client→kernel inbox), `poll_inbox` (drain the inbox); default methods `kernel_id_for_name` (start-or-get) and `dispatch_by_name` (the server-side half of kernel proxying); inherent extras beyond the port: `broadcast`, `list_specs`
- `dispatch` wraps `execute_request` in `status:busy`/`status:idle` iopub broadcasts and answers `kernel_info_request` from static info without invoking the backend

### `ActiveKernel`

- represents: one running kernel entry — `model`, `backend`, `inbox_rx`/`inbox_tx`, broadcast listeners

#### example(s)

```rust
use dyn_rt_jupyter_protocol::application::{execute_request, new_header};
use dyn_rt_jupyter_protocol::domain::{Channel, Envelope, Message, PROTOCOL_VERSION, msg};
use dyn_rt_jupyter_server::{
    DefaultKernelManager, ExecutionContext, KernelBackend, KernelInfo, KernelManager,
    KernelProvisioner, KernelReply, KernelSpec, LanguageInfo, ServerError, shell_reply,
};
use dyn_rt_reflect::{EntityMap, box_reflect, entity_map};

struct EchoKernel;
#[async_trait::async_trait(?Send)]
impl KernelBackend for EchoKernel {
    fn info(&self) -> KernelInfo {
        KernelInfo {
            protocol_version: PROTOCOL_VERSION.to_string(),
            implementation: "echo".to_string(),
            language_info: LanguageInfo {
                name: "markdown".to_string(),
                version: "1".to_string(),
                mimetype: "text/markdown".to_string(),
                file_extension: ".md".to_string(),
            },
            banner: "echo".to_string(),
        }
    }
    async fn handle(&mut self, request: &Message, _ctx: &ExecutionContext) -> Result<KernelReply, ServerError> {
        Ok(KernelReply {
            reply: Some(shell_reply(
                request,
                msg::EXECUTE_REPLY,
                entity_map! { "status" => "ok".to_string() },
            )),
            broadcasts: Vec::new(),
        })
    }
    async fn interrupt(&mut self) -> Result<(), ServerError> { Ok(()) }
    async fn shutdown(&mut self, _restart: bool) -> Result<(), ServerError> { Ok(()) }
}

struct EchoProvisioner;
#[async_trait::async_trait(?Send)]
impl KernelProvisioner for EchoProvisioner {
    fn list_specs(&self) -> Result<Vec<KernelSpec>, ServerError> {
        Ok(vec![KernelSpec {
            name: "dynrt".to_string(),
            display_name: "dyn-rt".to_string(),
            language: "markdown".to_string(),
            metadata: EntityMap::new(),
        }])
    }
    async fn launch(&self, name: &str, _md: Option<EntityMap>) -> Result<Box<dyn KernelBackend>, ServerError> {
        if name == "dynrt" {
            Ok(Box::new(EchoKernel))
        } else {
            Err(ServerError::UnknownKernel { name: name.to_string() })
        }
    }
}

let manager = DefaultKernelManager::new(Box::new(EchoProvisioner));
assert_eq!(manager.list_specs().unwrap()[0].name, "dynrt");

// start-or-get: the same kernel id comes back on the second call
let id = manager.kernel_id_for_name("dynrt").await.unwrap();
assert_eq!(manager.kernel_id_for_name("dynrt").await.unwrap(), id);
assert_eq!(manager.list_kernels().await.unwrap().len(), 1);

// kernel_info_request is answered by the server from static info
let info_req = Message {
    envelope: Envelope {
        header: new_header(msg::KERNEL_INFO_REQUEST, "s1", "tester"),
        parent_header: None,
        metadata: EntityMap::new(),
        content: box_reflect(EntityMap::new()),
        buffers: Vec::new(),
    },
    channel: Channel::Shell,
};
let reply = manager
    .dispatch(&id, info_req, &ExecutionContext::default()).await
    .unwrap();
assert_eq!(reply.reply.unwrap().envelope.header.msg_type, msg::KERNEL_INFO_REPLY);

// execute_request reaches the backend and gets an execute_reply
let reply = manager
    .dispatch(&id, execute_request("1 + 1", "cell-1", "s1", "tester"), &ExecutionContext::default()).await
    .unwrap();
assert_eq!(reply.reply.unwrap().envelope.header.msg_type, msg::EXECUTE_REPLY);

// dispatch_by_name starts the kernel if needed — the proxying entry point
let reply = manager
    .dispatch_by_name("dynrt", execute_request("x", "c2", "s1", "tester"), &ExecutionContext::default()).await
    .unwrap();
assert!(reply.reply.is_some());

// send_request + poll_inbox: the client->kernel inbox channel
manager
    .send_request(&id, execute_request("y", "c3", "s1", "tester")).await
    .unwrap();
assert_eq!(manager.poll_inbox(&id).await.unwrap().len(), 1);

// unknown spec names are rejected at launch
assert!(manager.kernel_id_for_name("nope").await.is_err());
```

## `src/adapters/server/sessions.rs`

The default in-process `SessionManager`: binds a notebook path to a running kernel. Creating a session fetches the notebook via the contents service, extracts its metadata (kernelspec name wins), and starts the kernel through the kernel manager.

### `DefaultSessionManager<C, K>`

- represents: session id → `SessionModel`, plus a path → session id index so the same path returns the same session (`create_or_get`)
- kernel name resolution: explicit request arg → notebook kernelspec metadata → `DEFAULT_KERNEL_NAME`

### `DEFAULT_KERNEL_NAME`

- represents: the fallback kernel name (`"dynrt"`) when neither the request nor the notebook metadata names one

#### example(s)

```rust
use dyn_rt_jupyter_protocol::domain::{Message, PROTOCOL_VERSION};
use dyn_rt_jupyter_server::{
    Content, ContentModel, ContentsService, CreateSessionRequest, DEFAULT_KERNEL_NAME,
    DefaultKernelManager, DefaultSessionManager, ExecutionContext, InMemoryContentsService,
    KernelBackend, KernelInfo, KernelManager, KernelProvisioner, KernelReply, KernelSpec,
    LanguageInfo, PatchSessionRequest, ServerError, SessionManager, empty_notebook,
};
use dyn_rt_reflect::EntityMap;

struct NullKernel;
#[async_trait::async_trait(?Send)]
impl KernelBackend for NullKernel {
    fn info(&self) -> KernelInfo {
        KernelInfo {
            protocol_version: PROTOCOL_VERSION.to_string(),
            implementation: "null".to_string(),
            language_info: LanguageInfo {
                name: "markdown".to_string(),
                version: "1".to_string(),
                mimetype: "text/markdown".to_string(),
                file_extension: ".md".to_string(),
            },
            banner: "null".to_string(),
        }
    }
    async fn handle(&mut self, _request: &Message, _ctx: &ExecutionContext) -> Result<KernelReply, ServerError> {
        Ok(KernelReply::default())
    }
    async fn interrupt(&mut self) -> Result<(), ServerError> { Ok(()) }
    async fn shutdown(&mut self, _restart: bool) -> Result<(), ServerError> { Ok(()) }
}

struct NullProvisioner;
#[async_trait::async_trait(?Send)]
impl KernelProvisioner for NullProvisioner {
    fn list_specs(&self) -> Result<Vec<KernelSpec>, ServerError> {
        Ok(vec![KernelSpec {
            name: "dynrt".to_string(),
            display_name: "dyn-rt".to_string(),
            language: "markdown".to_string(),
            metadata: EntityMap::new(),
        }])
    }
    async fn launch(&self, name: &str, _md: Option<EntityMap>) -> Result<Box<dyn KernelBackend>, ServerError> {
        if name == "dynrt" {
            Ok(Box::new(NullKernel))
        } else {
            Err(ServerError::UnknownKernel { name: name.to_string() })
        }
    }
}

let contents = InMemoryContentsService::new();
contents
    .save(
        "demo.ipynb",
        ContentModel {
            path: String::new(),
            content: Content::Notebook(empty_notebook()),
            created: String::new(),
            last_modified: String::new(),
        },
    ).await
    .unwrap();
let kernels = DefaultKernelManager::new(Box::new(NullProvisioner));
let sessions = DefaultSessionManager::new(contents.clone(), kernels.clone());

// no kernel_name and no kernelspec metadata -> DEFAULT_KERNEL_NAME
let req = CreateSessionRequest {
    path: "demo.ipynb".to_string(),
    kernel_name: None,
    notebook_metadata: None,
};
let session = sessions.create_or_get(req.clone()).await.unwrap();
assert_eq!(session.kernel.name, DEFAULT_KERNEL_NAME);
assert_eq!(session.path, "demo.ipynb");

// same path -> same session
let again = sessions.create_or_get(req).await.unwrap();
assert_eq!(again.id, session.id);
assert_eq!(sessions.list().await.unwrap().len(), 1);
assert_eq!(sessions.get(&session.id).await.unwrap().path, "demo.ipynb");

// patch the path
let patched = sessions
    .update(
        &session.id,
        PatchSessionRequest {
            path: Some("renamed.ipynb".to_string()),
            ..Default::default()
        },
    ).await
    .unwrap();
assert_eq!(patched.path, "renamed.ipynb");

// delete removes the session AND shuts the kernel down
sessions.delete(&session.id).await.unwrap();
assert!(sessions.list().await.unwrap().is_empty());
assert!(kernels.list_kernels().await.unwrap().is_empty());
```

## `src/adapters/server/dispatch.rs`

Message dispatch helpers: they build the protocol-conformant status/reply envelopes around a kernel's reply. The flow for an `execute_request` is `status:busy` (iopub) → kernel outputs (iopub) → `status:idle` (iopub) → `execute_reply` (shell), all parented to the request.

### `status_message`, `kernel_info_reply`, `shell_reply`

- represent: the iopub `status` message, the shell `kernel_info_reply`, and a generic shell reply envelope — all built via the protocol crate's `reply_envelope` (request as parent header)

### `execute_request_of`

- represents: parsing a request's content map as an `execute_request` (code + cell_id + flags)
- errors: `ServerError::InvalidRequest` when the content is not a map; protocol parse errors otherwise

#### example(s)

```rust
use dyn_rt_jupyter_protocol::application::execute_request;
use dyn_rt_jupyter_protocol::domain::{Channel, msg};
use dyn_rt_jupyter_server::{
    KernelInfo, LanguageInfo, execute_request_of, kernel_info_reply, shell_reply, status_message,
};
use dyn_rt_reflect::entity_map;

let req = execute_request("print('hi')", "cell-9", "s1", "tester");

let busy = status_message(&req, "busy");
assert_eq!(busy.channel, Channel::Iopub);
assert_eq!(busy.envelope.header.msg_type, msg::STATUS);

let info = KernelInfo {
    protocol_version: "5.4".to_string(),
    implementation: "echo".to_string(),
    language_info: LanguageInfo {
        name: "markdown".to_string(),
        version: "1".to_string(),
        mimetype: "text/markdown".to_string(),
        file_extension: ".md".to_string(),
    },
    banner: "echo".to_string(),
};
let reply = kernel_info_reply(&req, &info);
assert_eq!(reply.envelope.header.msg_type, msg::KERNEL_INFO_REPLY);

let shell = shell_reply(&req, msg::EXECUTE_REPLY, entity_map! { "status" => "ok".to_string() });
assert_eq!(shell.channel, Channel::Shell);

let exec = execute_request_of(&req).unwrap();
assert_eq!(exec.code, "print('hi')");
assert_eq!(exec.cell_id.as_deref(), Some("cell-9"));
```

## `src/error.rs`

One closed error enum for the module (ADR 0002).

### `ServerError`

- `UnknownKernel { name }` — a kernel/spec name the provisioner does not know (e.g. `kernel_id_for_name("nope")`)
- `NotFound { what, id }` — no kernel/session/contents path/checkpoint with that id
- `Contents { message }` — a contents operation failed (e.g. wrong type for the path)
- `Kernel { message }` — the kernel backend rejected or failed a request
- `InvalidRequest { message }` — the request envelope was invalid for the operation (e.g. non-map `execute_request` content)
- `Adapter(Box<dyn std::error::Error>)` — an underlying adapter failed; chained via `Error::source()`
- `From<JupyterProtocolError>` wraps protocol errors into `Adapter`

#### example(s)

```rust
use dyn_rt_jupyter_server::{ContentsService, InMemoryContentsService, ServerError};

let contents = InMemoryContentsService::new();
let err = contents.get("missing.ipynb", true).await.unwrap_err();
assert!(matches!(
    err,
    ServerError::NotFound {
        what: "contents path",
        ..
    }
));

let err = ServerError::UnknownKernel {
    name: "nope".to_string(),
};
assert_eq!(err.to_string(), "unknown kernel: nope");
```

## Setting up a server, step by step

To set up a jupyter server you provide the sub-systems in dependency order —
each step names the sub-system, what it does, and the call:

1. **KernelProvisioner** — knows the kernelspecs and launches backends.
   Implement `list_specs()` + `launch(name, notebook_metadata)`. Kernel crates
   ship their own (e.g. `MdUriRouterKernelProvisioner` for `dynrt`); `register_on`
   helpers stack more specs onto it.
2. **KernelManager** — the running-kernel registry + channels + dispatch.
   Default: `DefaultKernelManager::new(Box::new(provisioner))`. Custom: implement
   the `KernelManager` port.
3. **ContentsService** — the dumb store for notebooks/files. Default:
   `InMemoryContentsService::new()`.
4. **SessionManager** — binds notebook paths to kernels. Default:
   `DefaultSessionManager::new(contents.clone(), kernels.clone())`.
5. **Compose the server** — `DefaultJupyterServer::new(Box::new(provisioner))`
   builds steps 2–4 and implements all five role ports + the composite `Server`.
   Writing your own server instead? Implement the five role ports on your struct and
   add `impl Server for MyServer {}` — the composed flows come free.
6. **Store a notebook**: `server.save("demo.ipynb", ContentModel { content:
Content::Notebook(nb), .. }).await` (or `create_untitled(.., Some("ipynb"),
Some("notebook")).await` for `empty_notebook()`).
7. **Open a session**: `server.open_notebook_session("demo.ipynb", None).await` —
   resolves the kernel from the notebook's kernelspec metadata (fallback
   `DEFAULT_KERNEL_NAME`), starts it, returns the `SessionModel`.
8. **Run code**: `server.connect(&kernel_id).await` for the channel, then
   `server.handle(&kernel_id, execute_request(code, cell_id, session, user), &ctx).await`
   — the flow is `status:busy` → kernel outputs → `status:idle` → `execute_reply`.
   From a client process, `DefaultJupyterClient::new(InProcessTransport::new(server),
session, user)` drives steps 6–8 for you.
9. **Shut down**: `server.shutdown_kernel(&kernel_id).await` (or session delete, which also
   shuts the kernel down).

All port calls are `.await`ed — the examples below run inside an async context
(e.g. `#[tokio::main] async fn main()` in an app, `#[tokio::test] async fn …`
in tests).

Complete minimal example (executed):

```rust
use dyn_rt_jupyter_protocol::application::execute_request;
use dyn_rt_jupyter_protocol::domain::{Channel, Message, PROTOCOL_VERSION, msg};
use dyn_rt_jupyter_server::adapters::server::DefaultJupyterServer;
use dyn_rt_jupyter_server::domain::server::{
    Content, ContentModel, ContentsService, ExecutionContext, KernelBackend, KernelInfo,
    KernelManager, KernelProvisioner, KernelReply, KernelSpec, LanguageInfo, Server,
};
use dyn_rt_jupyter_server::error::ServerError;
use dyn_rt_reflect::{EntityMap, box_reflect, entity_map};

// step 1: a provisioner offering one kernel spec, "echo"
struct EchoProvisioner;
#[async_trait::async_trait(?Send)]
impl KernelProvisioner for EchoProvisioner {
    fn list_specs(&self) -> Result<Vec<KernelSpec>, ServerError> {
        Ok(vec![KernelSpec {
            name: "echo".to_string(),
            display_name: "echo".to_string(),
            language: "echo".to_string(),
            metadata: EntityMap::new(),
        }])
    }
    async fn launch(
        &self,
        name: &str,
        _nb: Option<EntityMap>,
    ) -> Result<Box<dyn KernelBackend>, ServerError> {
        struct Echo;
        #[async_trait::async_trait(?Send)]
impl KernelBackend for Echo {
            fn info(&self) -> KernelInfo {
                KernelInfo {
                    protocol_version: PROTOCOL_VERSION.to_string(),
                    implementation: "echo".to_string(),
                    language_info: LanguageInfo {
                        name: "echo".to_string(),
                        version: "0".to_string(),
                        mimetype: "text/plain".to_string(),
                        file_extension: ".txt".to_string(),
                    },
                    banner: "echo".to_string(),
                }
            }
            async fn handle(
                &mut self,
                req: &Message,
                _ctx: &ExecutionContext,
            ) -> Result<KernelReply, ServerError> {
                use dyn_rt_jupyter_protocol::application::reply_envelope;
                use dyn_rt_reflect::box_reflect;
                Ok(KernelReply {
                    reply: Some(Message {
                        envelope: reply_envelope(
                            &req.envelope,
                            msg::EXECUTE_REPLY,
                            box_reflect(entity_map! { "status" => "ok".to_string() }),
                        ),
                        channel: Channel::Shell,
                    }),
                    broadcasts: Vec::new(),
                })
            }
            async fn interrupt(&mut self) -> Result<(), ServerError> {
                Ok(())
            }
            async fn shutdown(&mut self, _restart: bool) -> Result<(), ServerError> {
                Ok(())
            }
        }
        if name == "echo" {
            Ok(Box::new(Echo))
        } else {
            Err(ServerError::UnknownKernel {
                name: name.to_string(),
            })
        }
    }
}

// steps 2-5: compose the default server (builds kernel manager + contents +
// session manager around the provisioner and implements all ports + Server)
let server = DefaultJupyterServer::new(Box::new(EchoProvisioner));

// step 6: store a notebook
server
    .save(
        "demo.ipynb",
        ContentModel {
            path: String::new(),
            content: Content::Notebook(dyn_rt_jupyter_server::empty_notebook()),
            created: String::new(),
            last_modified: String::new(),
        },
    ).await
    .unwrap();

// step 7: open a session (kernel resolved from the request arg here)
let session = server
    .open_notebook_session("demo.ipynb", Some("echo".to_string())).await
    .unwrap();
assert_eq!(session.kernel.name, "echo");

// step 8: connect a channel and execute a cell through the composite port
let bus = server.connect(&session.kernel.id).await.unwrap();
let reply = server
    .handle(
        &session.kernel.id,
        execute_request("hello", "cell-1", &session.id, "tester"),
        &ExecutionContext {
            session_id: session.id.clone(),
            ..Default::default()
        },
    ).await
    .unwrap();
assert_eq!(
    reply.reply.unwrap().envelope.header.msg_type,
    msg::EXECUTE_REPLY
);
// the channel saw status:busy then status:idle around the execution
let busy = bus.outgoing_rx.try_recv().unwrap();
let idle = bus.outgoing_rx.try_recv().unwrap();
assert_eq!(busy.envelope.header.msg_type, msg::STATUS);
assert_eq!(idle.envelope.header.msg_type, msg::STATUS);

// step 9: shut the kernel down
server.shutdown_kernel(&session.kernel.id).await.unwrap();
assert!(server.list_kernels().await.unwrap().is_empty());
```
