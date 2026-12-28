# dyn-rt-jupyter-client

The general-purpose client face of the jupyter protocol (ADR 0019): a
high-level `DefaultJupyterClient` offering session / contents / kernel calls plus
`execute` over a channel. All wire messages are built from
`dyn-rt-jupyter-protocol`; all server access sits behind the `ClientTransport`
port — the in-process adapter drives `dyn-rt-jupyter-server` directly today, a
wire (WS/REST/ZMQ) adapter implements the same port later.

Features:

- one **transport port** (`ClientTransport`) mirroring the whole server surface: sessions, contents, kernelspecs/kernels, and the channel ops (`connect` / `send` / `dispatch` / `dispatch_pending`) — plus the composite **`Client` port** (ADR 0024) that bundles a transport with the client identity and adds the high-level ops as default methods
- the high-level **`DefaultJupyterClient<T: ClientTransport>`**: `open_session`, `get_contents` / `save_contents`, `kernel_specs`, `list_kernels`, `kernel_info`, and `execute(code) -> ExecuteOutcome { reply, outputs }`
- **`InProcessTransport<S: Server = DefaultJupyterServer>`** adapter over any jupyter-server `Server` port (the `DefaultJupyterServer` by default)
- one closed `ClientError` enum (`#[non_exhaustive]`)

Use cases:

- driving a dyn-rt notebook end-to-end from a program or test: save a `.ipynb`, open a session, execute cells, read the iopub outputs
- the client half of every md-uri-router-kernel / fn-kernel scenario (cells are markdown carrying URI-tagged directives)
- the same call pattern a real JupyterLab/VS Code client uses — only the transport differs

## What it means to be a JupyterClient

A jupyter client is **one transport seam plus one composite port** — everything
else is the default implementation on top:

```
Client  (composite port, ADR 0024: what it means to BE a client)
└── ClientTransport   the only inner seam — how the client reaches a server
    ├── InProcessTransport   default adapter: drives any Server port in-process (DefaultJupyterServer by default)
    └── (wire adapter later: WS/REST/ZMQ implementing the same port)
DefaultJupyterClient<T: ClientTransport>   the default Client impl (default adapter, ADR 0024)
ExecuteOutcome                              one execute_request's reply + iopub outputs
```

The sub-systems, what they do, and where the full example lives:

1. **`ClientTransport`** (port) — the server access the client talks to: REST-ish
   ops (sessions / contents / kernelspecs / kernels) plus the channel ops
   (`connect` → `KernelChannelBus`, `send` into the kernel inbox, `dispatch`,
   `dispatch_pending`). Full example:
   [`src/domain/client/ports.rs`](#srcdomainclientportsrs).
2. **`Client`** (composite port) — `Client: ClientTransport` + the client identity
   (`session()`, `username()` — stamped into every wire message header), with the
   high-level ops as default methods: `ctx`, `open_session`, `kernel_info`,
   `execute(...) -> ExecuteOutcome`. Any transport becomes a full client via
   `impl Client for MyTransport { … }`. Full example:
   [`src/domain/client/ports.rs`](#srcdomainclientportsrs).
3. **`InProcessTransport<S: Server>`** (default adapter) — a `ClientTransport` over any
   `Server` port (`DefaultJupyterServer` by default, or a shared `Arc<dyn Server>`);
   every port method is a thin forward to the server's role ports. Full example:
   [`src/adapters/client/inprocess.rs`](#srcadaptersclientinprocessrs).
4. **`DefaultJupyterClient<T>`** (default `Client` impl, application layer) —
   implements `ClientTransport` by delegating to its inner transport plus `Client`;
   adds the ergonomic pass-throughs (`save_contents`, `list_kernels`, …). Full
   example: [`src/adapters/client/default_client.rs`](#srcadaptersclientdefault_clientrs).

## Contents

- [What it means to be a JupyterClient](#what-it-means-to-be-a-jupyterclient)
- [Setting up a client, step by step](#setting-up-a-client-step-by-step)
- **domain**
  - [`src/domain/client/ports.rs`](#srcdomainclientportsrs) — the `ClientTransport` port + the composite `Client` port + `ExecuteOutcome`
- **adapters** (the DEFAULT adapters, ADR 0024 — no application layer remains; the use cases are the composite `Client` port's default methods in `src/domain/client/ports.rs`)
  - [`src/adapters/client/inprocess.rs`](#srcadaptersclientinprocessrs) — `InProcessTransport`
  - [`src/adapters/client/default_client.rs`](#srcadaptersclientdefault_clientrs) — `DefaultJupyterClient` (the default `Client` impl)
- [`src/error.rs`](#srcerrorrs) — `ClientError` (variant brief + example)

## `src/domain/client/ports.rs`

The transport seam (how the client reaches a jupyter server) plus the
composite client port.

### `ClientTransport` (port)

- represents: the server access a client talks to — REST-ish operations (sessions, contents, kernels) plus the channel connection for wire messages
- sessions: `create_session`, `get_session`, `list_sessions`, `update_session`, `delete_session`
- contents: `get_contents`, `save_contents`, `create_untitled`, `rename_contents`, `delete_contents`, `create_checkpoint`
- kernels: `list_kernel_specs`, `start_kernel`, `list_kernels`, `interrupt_kernel`, `shutdown_kernel`
- channels: `connect -> KernelChannelBus`, `send` (into the kernel inbox), `dispatch` (one message, returns the shell reply), `dispatch_pending` (drain the inbox, last reply)

#### example(s)

```rust
use dyn_rt_jupyter_client::domain::client::ClientTransport;
use dyn_rt_jupyter_client::error::ClientError;
use dyn_rt_jupyter_server::domain::server::SessionModel;

// any transport can be driven generically through the port
#[allow(dead_code)] // illustrative: wire it to a concrete transport in real code
fn session_paths<T: ClientTransport>(t: &T) -> Result<Vec<String>, ClientError> {
    Ok(t
        .list_sessions()?
        .iter()
        .map(|s: &SessionModel| s.path.clone())
        .collect())
}
```

### `Client` (composite port, ADR 0024)

- represents: what it means to BE a jupyter client — `Client: ClientTransport` plus the client identity. The transport port stays the only inner seam; any transport becomes a full client via `impl Client for MyTransport { fn session…; fn username… }`
- required: `session() -> &str`, `username() -> &str` (envelope identity)
- default methods: `ctx(session_id)`, `open_session(path, kernel_name)`, `kernel_info(kernel_id)`, `execute(kernel_id, code, cell_id, session_id) -> ExecuteOutcome { reply, outputs }`
- `DefaultJupyterClient<T>` implements both ports (delegating transport), so it is the default client out of the box

#### example(s)

```rust
use dyn_rt_jupyter_client::adapters::client::inprocess::InProcessTransport;
use dyn_rt_jupyter_client::domain::client::Client;
use dyn_rt_jupyter_client::{DefaultJupyterClient, ExecuteOutcome};
use dyn_rt_jupyter_protocol::domain::msg;
use dyn_rt_jupyter_server::adapters::server::DefaultJupyterServer;

// drive any C: Client through the composite port only
fn run<C: Client>(client: &C) -> String {
    let session = client
        .open_session("demo.ipynb", Some("echo".to_string()))
        .unwrap();
    let outcome: ExecuteOutcome = client
        .execute(&session.kernel.id, "# hi", "cell-1", &session.id)
        .unwrap();
    format!("{}|{}", session.kernel.name, outcome.reply.envelope.header.msg_type)
}

// the default client over the default in-process server (needs a notebook saved first)
fn demo() -> String {
    let server = DefaultJupyterServer::new(Box::new(EchoProvisioner));
    let client = DefaultJupyterClient::new(InProcessTransport::new(server), "s", "tester");
    client
        .save_contents(
            "demo.ipynb",
            dyn_rt_jupyter_server::domain::server::ContentModel {
                path: String::new(),
                content: dyn_rt_jupyter_server::domain::server::Content::Notebook(
                    dyn_rt_jupyter_server::empty_notebook(),
                ),
                created: String::new(),
                last_modified: String::new(),
            },
        )
        .unwrap();
    run(&client)
}

// minimal echo provisioner (see the jupyter-server README for the full one)
struct EchoProvisioner;
impl dyn_rt_jupyter_server::domain::server::KernelProvisioner for EchoProvisioner {
    fn list_specs(
        &self,
    ) -> Result<Vec<dyn_rt_jupyter_server::domain::server::KernelSpec>, dyn_rt_jupyter_server::error::ServerError>
    {
        Ok(vec![dyn_rt_jupyter_server::domain::server::KernelSpec {
            name: "echo".to_string(),
            display_name: "echo".to_string(),
            language: "echo".to_string(),
            metadata: dyn_rt_reflect::EntityMap::new(),
        }])
    }
    fn launch(
        &self,
        kernel_name: &str,
        _nb: Option<dyn_rt_reflect::EntityMap>,
    ) -> Result<Box<dyn dyn_rt_jupyter_server::domain::server::KernelBackend>, dyn_rt_jupyter_server::error::ServerError>
    {
        struct Echo;
        impl dyn_rt_jupyter_server::domain::server::KernelBackend for Echo {
            fn info(&self) -> dyn_rt_jupyter_server::domain::server::KernelInfo {
                dyn_rt_jupyter_server::domain::server::KernelInfo {
                    protocol_version: "5.4".to_string(),
                    implementation: "echo".to_string(),
                    language_info: dyn_rt_jupyter_server::domain::server::LanguageInfo {
                        name: "echo".to_string(),
                        version: "0".to_string(),
                        mimetype: "text/plain".to_string(),
                        file_extension: ".txt".to_string(),
                    },
                    banner: "echo".to_string(),
                }
            }
            fn handle(
                &mut self,
                req: &dyn_rt_jupyter_protocol::domain::Message,
                _ctx: &dyn_rt_jupyter_server::domain::server::ExecutionContext,
            ) -> Result<dyn_rt_jupyter_server::domain::server::KernelReply, dyn_rt_jupyter_server::error::ServerError>
            {
                use dyn_rt_jupyter_protocol::application::reply_envelope;
                use dyn_rt_jupyter_protocol::domain::{Channel, msg};
                use dyn_rt_reflect::{box_reflect, entity_map};
                Ok(dyn_rt_jupyter_server::domain::server::KernelReply {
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
            fn interrupt(&mut self) -> Result<(), dyn_rt_jupyter_server::error::ServerError> {
                Ok(())
            }
            fn shutdown(&mut self, _r: bool) -> Result<(), dyn_rt_jupyter_server::error::ServerError> {
                Ok(())
            }
        }
        if kernel_name == "echo" {
            Ok(Box::new(Echo))
        } else {
            Err(dyn_rt_jupyter_server::error::ServerError::UnknownKernel {
                name: kernel_name.to_string(),
            })
        }
    }
}

assert_eq!(demo(), "echo|execute_reply");
```

## `src/adapters/client/inprocess.rs`

The in-process client transport: drives a `dyn-rt-jupyter-server`
`DefaultJupyterServer` directly. Every port method is a thin forward to the
server's contents / session / kernel managers.

### `InProcessTransport`

- represents: a `ClientTransport` over an owned `DefaultJupyterServer`
- methods: `new(server)`, `server() -> &DefaultJupyterServer`, plus the full `ClientTransport` impl

#### example(s)

```rust
use dyn_rt_jupyter_client::adapters::client::inprocess::InProcessTransport;
use dyn_rt_jupyter_client::domain::client::ClientTransport;
use dyn_rt_jupyter_protocol::domain::{Message, PROTOCOL_VERSION};
use dyn_rt_jupyter_server::adapters::server::default_server::DefaultJupyterServer;
use dyn_rt_jupyter_server::domain::server::{
    ExecutionContext, KernelBackend, KernelInfo, KernelManager, KernelProvisioner, KernelReply,
    KernelSpec, LanguageInfo,
};
use dyn_rt_jupyter_server::ServerError;
use dyn_rt_reflect::EntityMap;

struct NullKernel;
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
    fn handle(&mut self, _r: &Message, _c: &ExecutionContext) -> Result<KernelReply, ServerError> {
        Ok(KernelReply::default())
    }
    fn interrupt(&mut self) -> Result<(), ServerError> { Ok(()) }
    fn shutdown(&mut self, _restart: bool) -> Result<(), ServerError> { Ok(()) }
}

struct NullProvisioner;
impl KernelProvisioner for NullProvisioner {
    fn list_specs(&self) -> Result<Vec<KernelSpec>, ServerError> {
        Ok(vec![KernelSpec {
            name: "dynrt".to_string(),
            display_name: "dyn-rt".to_string(),
            language: "markdown".to_string(),
            metadata: EntityMap::new(),
        }])
    }
    fn launch(&self, name: &str, _md: Option<EntityMap>) -> Result<Box<dyn KernelBackend>, ServerError> {
        if name == "dynrt" {
            Ok(Box::new(NullKernel))
        } else {
            Err(ServerError::UnknownKernel { name: name.to_string() })
        }
    }
}

let server = DefaultJupyterServer::new(Box::new(NullProvisioner));
let t = InProcessTransport::new(server);

// contents through the port
let untitled = t.create_untitled("", Some("ipynb"), Some("notebook")).unwrap();
assert_eq!(untitled.path, "untitled.ipynb");
assert!(t.get_contents("untitled.ipynb", true).is_ok());
t.delete_contents("untitled.ipynb").unwrap();
assert!(t.get_contents("untitled.ipynb", true).is_err());

// kernels through the port, and the server is reachable for direct access
assert_eq!(t.list_kernel_specs().unwrap()[0].name, "dynrt");
let kernel = t.start_kernel("dynrt").unwrap();
assert_eq!(t.list_kernels().unwrap().len(), 1);
assert_eq!(t.server().kernels.list_kernels().unwrap().len(), 1);
t.shutdown_kernel(&kernel.id).unwrap();
assert!(t.list_kernels().unwrap().is_empty());
```

## `src/adapters/client/default_client.rs`

The high-level client. All protocol messages are built here; all transport is
behind the port.

### `DefaultJupyterClient<T: ClientTransport>`

- represents: a general-purpose jupyter client bound to a client session id + username (stamped into every wire message header)
- methods: `new(transport, session, username)`; sessions (`open_session`, `get_session`, `update_session`, `list_sessions`, `close_session`); contents (`get_contents`, `save_contents`, `create_untitled`, `checkpoint`); kernels (`kernel_specs`, `list_kernels`, `interrupt`, `shutdown`, `kernel_info`); and `execute(kernel_id, code, cell_id, session_id) -> ExecuteOutcome`

### `ExecuteOutcome`

- represents: the result of one `execute_request` — `reply: Message` (the shell `execute_reply`) plus `outputs: Vec<Message>` (the iopub broadcasts — `status:busy`, kernel outputs, `status:idle` — in order)

#### usage

`execute` connects a fresh channel, sends the `execute_request` into the
kernel inbox, dispatches pending inbox messages, and drains the channel's
broadcasts. The code string is the only cell content that crosses the wire —
for dyn-rt that code is markdown carrying URI-tagged directives.

#### example(s)

```rust
use dyn_rt_jupyter_client::adapters::client::inprocess::InProcessTransport;
use dyn_rt_jupyter_client::DefaultJupyterClient;
use dyn_rt_jupyter_protocol::application::reply_envelope;
use dyn_rt_jupyter_protocol::domain::{Channel, Message, PROTOCOL_VERSION, msg};
use dyn_rt_jupyter_server::adapters::server::default_server::DefaultJupyterServer;
use dyn_rt_jupyter_server::domain::server::{
    Content, ContentModel, ExecutionContext, KernelBackend, KernelInfo, KernelProvisioner,
    KernelReply, KernelSpec, LanguageInfo,
};
use dyn_rt_jupyter_server::{ServerError, empty_notebook, shell_reply};
use dyn_rt_reflect::{EntityMap, box_reflect, entity_map};

struct EchoKernel;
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
    fn handle(&mut self, request: &Message, _ctx: &ExecutionContext) -> Result<KernelReply, ServerError> {
        let stream = Message {
            envelope: reply_envelope(
                &request.envelope,
                msg::STREAM,
                box_reflect(entity_map! {
                    "name" => "stdout".to_string(),
                    "text" => "echo!\n".to_string(),
                }),
            ),
            channel: Channel::Iopub,
        };
        Ok(KernelReply {
            reply: Some(shell_reply(
                request,
                msg::EXECUTE_REPLY,
                entity_map! { "status" => "ok".to_string() },
            )),
            broadcasts: vec![stream],
        })
    }
    fn interrupt(&mut self) -> Result<(), ServerError> { Ok(()) }
    fn shutdown(&mut self, _restart: bool) -> Result<(), ServerError> { Ok(()) }
}

struct EchoProvisioner;
impl KernelProvisioner for EchoProvisioner {
    fn list_specs(&self) -> Result<Vec<KernelSpec>, ServerError> {
        Ok(vec![KernelSpec {
            name: "dynrt".to_string(),
            display_name: "dyn-rt".to_string(),
            language: "markdown".to_string(),
            metadata: EntityMap::new(),
        }])
    }
    fn launch(&self, name: &str, _md: Option<EntityMap>) -> Result<Box<dyn KernelBackend>, ServerError> {
        if name == "dynrt" {
            Ok(Box::new(EchoKernel))
        } else {
            Err(ServerError::UnknownKernel { name: name.to_string() })
        }
    }
}

let server = DefaultJupyterServer::new(Box::new(EchoProvisioner));
let client = DefaultJupyterClient::new(InProcessTransport::new(server), "client-session", "tester");

// contents
let saved = client
    .save_contents(
        "demo.ipynb",
        ContentModel {
            path: String::new(),
            content: Content::Notebook(empty_notebook()),
            created: String::new(),
            last_modified: String::new(),
        },
    )
    .unwrap();
assert_eq!(saved.path, "demo.ipynb");
assert!(matches!(
    client.get_contents("demo.ipynb", true).unwrap().content,
    Content::Notebook(_)
));

// kernelspecs + session (kernel name comes from the notebook or the default)
assert_eq!(client.kernel_specs().unwrap()[0].name, "dynrt");
let session = client.open_session("demo.ipynb", None).unwrap();
assert_eq!(session.kernel.name, "dynrt");
assert_eq!(client.list_kernels().unwrap().len(), 1);

// kernel_info via direct dispatch (no channel)
let info = client.kernel_info(&session.kernel.id).unwrap();
assert_eq!(info.envelope.header.msg_type, msg::KERNEL_INFO_REPLY);

// execute one cell: execute_reply + iopub outputs (busy, stream, idle)
let outcome = client
    .execute(&session.kernel.id, "hello", "cell-1", &session.id)
    .unwrap();
assert_eq!(outcome.reply.envelope.header.msg_type, msg::EXECUTE_REPLY);
let types: Vec<&str> = outcome
    .outputs
    .iter()
    .map(|m| m.envelope.header.msg_type.as_str())
    .collect();
assert_eq!(types, vec![msg::STATUS, msg::STREAM, msg::STATUS]);

client.close_session(&session.id).unwrap();
assert!(client.list_sessions().unwrap().is_empty());
assert!(client.list_kernels().unwrap().is_empty());
```

## `src/error.rs`

One closed error enum for the module (ADR 0002).

### `ClientError`

- `Server(String)` — the server side rejected the call; converted `From<ServerError>` (e.g. unknown kernel, missing session)
- `Protocol(String)` — building or reading a protocol message failed; converted `From<JupyterProtocolError>`
- `NoReply { msg_type }` — no reply arrived on the channel for the expected message type (e.g. `execute` when the kernel produced no shell reply)
- `Adapter(Box<dyn std::error::Error>)` — an underlying adapter failed; chained via `Error::source()`

#### example(s)

```rust
use dyn_rt_jupyter_client::ClientError;
use dyn_rt_jupyter_server::ServerError;

// server errors surface as ClientError::Server
let err = ClientError::from(ServerError::UnknownKernel {
    name: "nope".to_string(),
});
assert!(matches!(err, ClientError::Server(_)));
assert_eq!(err.to_string(), "server error: unknown kernel: nope");

let err = ClientError::NoReply {
    msg_type: "execute_reply".to_string(),
};
assert_eq!(err.to_string(), "no reply for execute_reply");
```

## Setting up a client, step by step

To set up a jupyter client you pick a transport and wrap it — each step names
the sub-system, what it does, and the call:

1. **Have a server** — anything implementing the server ports; the default is
   `DefaultJupyterServer` (see the jupyter-server README's step-by-step).
2. **Create a transport** — `InProcessTransport::new(server)` for in-process;
   later a wire adapter implementing `ClientTransport` (same port, remote server).
3. **Wrap it in a client** — `DefaultJupyterClient::new(transport, "my-session",
"tester")`; the session id + username go into every wire message header.
   Writing your own client? Implement `ClientTransport` + `impl Client for
MyTransport { fn session…; fn username… }` — the high-level ops come free.
4. **Store a notebook**: `client.save_contents("demo.ipynb", ContentModel { content:
Content::Notebook(nb), .. })` (or `create_untitled(.., Some("ipynb"),
Some("notebook"))`).
5. **Open a session**: `client.open_session("demo.ipynb", None)` — the server
   resolves the kernel from the notebook's kernelspec metadata (fallback
   `DEFAULT_KERNEL_NAME`) and starts it; you get back the `SessionModel`.
6. **Inspect**: `client.kernel_specs()`, `client.list_kernels()`,
   `client.kernel_info(&kernel_id)` (answered without a channel).
7. **Execute cells**: `client.execute(&kernel_id, code, cell_id, &session_id) ->
ExecuteOutcome { reply, outputs }` — connects a fresh channel, sends the
   `execute_request`, and returns the shell `execute_reply` plus the ordered iopub
   broadcasts (`status:busy`, kernel outputs, `status:idle`). For dyn-rt the code
   is markdown carrying URI-tagged directives.
8. **Clean up**: `client.close_session(&session.id)` (also shuts the kernel down),
   or `client.shutdown(&kernel_id)`.

Complete minimal example (executed):

```rust
use dyn_rt_jupyter_client::adapters::client::inprocess::InProcessTransport;
use dyn_rt_jupyter_client::DefaultJupyterClient;
use dyn_rt_jupyter_protocol::application::reply_envelope;
use dyn_rt_jupyter_protocol::domain::{Channel, Message, PROTOCOL_VERSION, msg};
use dyn_rt_jupyter_server::adapters::server::DefaultJupyterServer;
use dyn_rt_jupyter_server::domain::server::{
    Content, ContentModel, ExecutionContext, KernelBackend, KernelInfo, KernelProvisioner,
    KernelReply, KernelSpec, LanguageInfo,
};
use dyn_rt_jupyter_server::{ServerError, empty_notebook};
use dyn_rt_reflect::{EntityMap, box_reflect, entity_map};

// step 1: a server with one kernel spec, "echo" (kernel echoes a stream output)
struct EchoProvisioner;
impl KernelProvisioner for EchoProvisioner {
    fn list_specs(&self) -> Result<Vec<KernelSpec>, ServerError> {
        Ok(vec![KernelSpec {
            name: "echo".to_string(),
            display_name: "echo".to_string(),
            language: "echo".to_string(),
            metadata: EntityMap::new(),
        }])
    }
    fn launch(
        &self,
        name: &str,
        _md: Option<EntityMap>,
    ) -> Result<Box<dyn KernelBackend>, ServerError> {
        struct Echo;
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
            fn handle(
                &mut self,
                req: &Message,
                _ctx: &ExecutionContext,
            ) -> Result<KernelReply, ServerError> {
                let stream = Message {
                    envelope: reply_envelope(
                        &req.envelope,
                        msg::STREAM,
                        box_reflect(entity_map! {
                            "name" => "stdout".to_string(),
                            "text" => "echo!\n".to_string(),
                        }),
                    ),
                    channel: Channel::Iopub,
                };
                Ok(KernelReply {
                    reply: Some(Message {
                        envelope: reply_envelope(
                            &req.envelope,
                            msg::EXECUTE_REPLY,
                            box_reflect(entity_map! { "status" => "ok".to_string() }),
                        ),
                        channel: Channel::Shell,
                    }),
                    broadcasts: vec![stream],
                })
            }
            fn interrupt(&mut self) -> Result<(), ServerError> {
                Ok(())
            }
            fn shutdown(&mut self, _r: bool) -> Result<(), ServerError> {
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

let server = DefaultJupyterServer::new(Box::new(EchoProvisioner));

// steps 2-3: transport + client
let client = DefaultJupyterClient::new(InProcessTransport::new(server), "client-session", "tester");

// step 4: store a notebook
client
    .save_contents(
        "demo.ipynb",
        ContentModel {
            path: String::new(),
            content: Content::Notebook(empty_notebook()),
            created: String::new(),
            last_modified: String::new(),
        },
    )
    .unwrap();

// step 5: open a session
let session = client
    .open_session("demo.ipynb", Some("echo".to_string()))
    .unwrap();
assert_eq!(session.kernel.name, "echo");

// step 7: execute a cell — reply + ordered iopub outputs
let outcome = client
    .execute(&session.kernel.id, "hello", "cell-1", &session.id)
    .unwrap();
assert_eq!(outcome.reply.envelope.header.msg_type, msg::EXECUTE_REPLY);
let types: Vec<&str> = outcome
    .outputs
    .iter()
    .map(|m| m.envelope.header.msg_type.as_str())
    .collect();
assert_eq!(types, vec![msg::STATUS, msg::STREAM, msg::STATUS]);

// step 8: clean up
client.close_session(&session.id).unwrap();
assert!(client.list_sessions().unwrap().is_empty());
assert!(client.list_kernels().unwrap().is_empty());
```
