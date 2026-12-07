# Examples — `jupyter-server` (Rust)

Module crate: `dyn-rt-jupyter-server` (`libs/rust/runtime/jupyter-server`).
The default composed jupyter server (ADR 0019): five sync port roles in the
domain (`KernelBackend`, `KernelProvisioner`, `KernelManager`,
`ContentsService`, `SessionManager`), default in-process implementations in
the application layer, and the composed `InProcessServer` adapter. Clients
only ever speak the jupyter protocol; all dyn-rt interpretation happens inside
kernels (see [md-router-kernel.md](md-router-kernel.md)).

Every snippet below was executed against the current code.

## A minimal kernel + provisioner, composed into an `InProcessServer`

```rust
use dyn_rt_jupyter_protocol::application::{parse_execute_request, reply_envelope};
use dyn_rt_jupyter_protocol::domain::{Channel, Message, msg};
use dyn_rt_jupyter_server::adapters::server::inprocess::InProcessServer;
use dyn_rt_jupyter_server::domain::server::{
    ExecutionContext, KernelBackend, KernelInfo, KernelProvisioner, KernelReply, KernelSpec,
    LanguageInfo,
};
use dyn_rt_jupyter_server::error::ServerError;
use dyn_rt_reflect::{EntityMap, Reflect, box_reflect, entity_map};

struct EchoKernel;

impl KernelBackend for EchoKernel {
    fn info(&self) -> KernelInfo {
        KernelInfo {
            protocol_version: dyn_rt_jupyter_protocol::domain::PROTOCOL_VERSION.to_string(),
            implementation: "echo-kernel".to_string(),
            language_info: LanguageInfo {
                name: "echo".to_string(),
                version: "0.1".to_string(),
                mimetype: "text/plain".to_string(),
                file_extension: ".echo".to_string(),
            },
            banner: "echo kernel".to_string(),
        }
    }
    fn handle(&mut self, request: &Message, _ctx: &ExecutionContext) -> Result<KernelReply, ServerError> {
        let content = request.envelope.content.reflect_as_any().downcast_ref::<EntityMap>().unwrap();
        let exec = parse_execute_request(content).unwrap();
        let stream = Message {
            envelope: reply_envelope(&request.envelope, msg::STREAM, box_reflect(entity_map! {
                "name" => "stdout".to_string(),
                "text" => format!("echo: {}", exec.code.trim_end()),
            })),
            channel: Channel::Iopub,
        };
        let reply = Message {
            envelope: reply_envelope(&request.envelope, msg::EXECUTE_REPLY, box_reflect(entity_map! {
                "status" => "ok".to_string(),
                "execution_count" => 1i64,
                "user_expressions" => EntityMap::new(),
            })),
            channel: Channel::Shell,
        };
        Ok(KernelReply { reply: Some(reply), broadcasts: vec![stream] })
    }
    fn interrupt(&mut self) -> Result<(), ServerError> { Ok(()) }
    fn shutdown(&mut self, _restart: bool) -> Result<(), ServerError> { Ok(()) }
}

struct EchoProvisioner;

impl KernelProvisioner for EchoProvisioner {
    fn list_specs(&self) -> Result<Vec<KernelSpec>, ServerError> {
        Ok(vec![KernelSpec {
            name: "echo".to_string(),
            display_name: "Echo".to_string(),
            language: "echo".to_string(),
            metadata: EntityMap::new(),
        }])
    }
    fn launch(&self, kernel_name: &str, _meta: Option<EntityMap>) -> Result<Box<dyn KernelBackend>, ServerError> {
        if kernel_name == "echo" { Ok(Box::new(EchoKernel)) } else { Err(ServerError::UnknownKernel { name: kernel_name.to_string() }) }
    }
}

let server = InProcessServer::new(Box::new(EchoProvisioner));
assert_eq!(server.kernels.list_specs().unwrap()[0].name, "echo");
```

## Drive it through the ports: contents, session, kernel, channels

```rust
# use dyn_rt_jupyter_protocol::application::execute_request;
# use dyn_rt_jupyter_protocol::domain::msg;
# use dyn_rt_jupyter_server::adapters::server::inprocess::InProcessServer;
# use dyn_rt_jupyter_server::domain::server::{ContentsService, CreateSessionRequest, KernelManager, SessionManager};
# use dyn_rt_jupyter_server::domain::server::{Content, ContentModel};
# use dyn_rt_jupyter_server::domain::server::{KernelBackend, KernelProvisioner, KernelSpec, KernelInfo, LanguageInfo, ExecutionContext, KernelReply};
# use dyn_rt_jupyter_server::error::ServerError;
# use dyn_rt_jupyter_protocol::domain::{Channel, Message};
# use dyn_rt_jupyter_protocol::application::{parse_execute_request, reply_envelope};
# use dyn_rt_reflect::{EntityMap, Reflect, box_reflect, entity_map};
# struct EchoKernel;
# impl KernelBackend for EchoKernel {
#     fn info(&self) -> KernelInfo { unimplemented!() }
#     fn handle(&mut self, _r: &Message, _c: &ExecutionContext) -> Result<KernelReply, ServerError> { unimplemented!() }
#     fn interrupt(&mut self) -> Result<(), ServerError> { Ok(()) }
#     fn shutdown(&mut self, _r: bool) -> Result<(), ServerError> { Ok(()) }
# }
# struct EchoProvisioner;
# impl KernelProvisioner for EchoProvisioner {
#     fn list_specs(&self) -> Result<Vec<KernelSpec>, ServerError> { Ok(vec![]) }
#     fn launch(&self, _n: &str, _m: Option<EntityMap>) -> Result<Box<dyn KernelBackend>, ServerError> { Ok(Box::new(EchoKernel)) }
# }
# let server = InProcessServer::new(Box::new(EchoProvisioner));
// 1. store a notebook via the contents service
let nb = dyn_rt_reflect::entity_map! {
    "cells" => Vec::<EntityMap>::new(),
    "metadata" => entity_map! {
        "kernelspec" => entity_map! { "name" => "echo".to_string(), "display_name" => "Echo".to_string(), "language" => "echo".to_string() },
    },
    "nbformat" => 4i64,
    "nbformat_minor" => 5i64,
};
server.contents.save(
    "demo.ipynb",
    ContentModel {
        path: "demo.ipynb".to_string(),
        content: Content::Notebook(dyn_rt_jupyter_protocol::domain::Notebook::from_map(nb)),
        created: String::new(),
        last_modified: String::new(),
    },
).unwrap();

// 2. open a session: notebook metadata locks in the kernel ("echo")
let session = server.sessions.create_or_get(CreateSessionRequest {
    path: "demo.ipynb".to_string(),
    kernel_name: None,
    notebook_metadata: None,
}).unwrap();
assert_eq!(session.kernel.name, "echo");

// 3. connect the kernel's channels and dispatch an execute_request
let bus = server.kernels.connect_channels(&session.kernel.id).unwrap();
let request = execute_request("hello channels", "code-0001", "s", "u");
server.kernels.send_request(&session.kernel.id, request.clone()).unwrap();
let pending = server.kernels.poll_inbox(&session.kernel.id).unwrap();
let ctx = ExecutionContext { session_id: session.id.clone(), notebook_metadata: None, cell_metadata: None };
let reply = server.kernels.dispatch(&session.kernel.id, pending.into_iter().next().unwrap(), &ctx).unwrap();
assert_eq!(reply.reply.as_ref().unwrap().envelope.header.msg_type, msg::EXECUTE_REPLY);
// the iopub side saw busy -> stream -> idle
let kinds: Vec<String> = bus.outgoing_rx.try_iter().map(|m| m.envelope.header.msg_type).collect();
assert_eq!(kinds, vec![msg::STATUS.to_string(), msg::STREAM.to_string(), msg::STATUS.to_string()]);
```
