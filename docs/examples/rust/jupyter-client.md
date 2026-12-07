# Examples — `jupyter-client` (Rust)

Module crate: `dyn-rt-jupyter-client` (`libs/rust/runtime/jupyter-client`).
The general-purpose client face of the jupyter protocol (ADR 0019):
high-level session / contents / kernel calls and `execute()` over a
`ClientTransport` port. The in-process adapter drives a `dyn-rt-jupyter-server`;
a wire (ZMQ/WS) adapter can wrap the same port later.

Every snippet below was executed against the current code.

## End-to-end against an in-process server

```rust
use dyn_rt_jupyter_client::adapters::client::inprocess::InProcessTransport;
use dyn_rt_jupyter_client::application::client::JupyterClient;
use dyn_rt_jupyter_protocol::adapters::nbformat::serde_json::SerdeJsonNotebookCodec;
use dyn_rt_jupyter_protocol::domain::{NotebookCodec, msg};
use dyn_rt_jupyter_server::adapters::server::inprocess::InProcessServer;
use dyn_rt_jupyter_server::domain::server::{
    Content, ContentModel, KernelBackend, KernelInfo, KernelProvisioner, KernelReply, KernelSpec,
    LanguageInfo, ExecutionContext,
};
use dyn_rt_jupyter_server::error::ServerError;
use dyn_rt_jupyter_protocol::application::{parse_execute_request, reply_envelope};
use dyn_rt_jupyter_protocol::domain::{Channel, Message};
use dyn_rt_reflect::{EntityMap, Reflect, box_reflect, entity_map};

// a tiny downstream kernel (in a real setup this is dyn-rt-md-router-kernel + handlers)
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
    fn launch(&self, name: &str, _meta: Option<EntityMap>) -> Result<Box<dyn KernelBackend>, ServerError> {
        if name == "echo" { Ok(Box::new(EchoKernel)) } else { Err(ServerError::UnknownKernel { name: name.to_string() }) }
    }
}

let server = InProcessServer::new(Box::new(EchoProvisioner));
let client = JupyterClient::new(InProcessTransport::new(server), "client-session", "tester");

// store a notebook (here built in code; the serde-json codec loads .ipynb files)
let codec = SerdeJsonNotebookCodec;
let nb = codec.from_json(concat!(
    "{\"cells\":[],\"metadata\":{\"kernelspec\":{\"name\":\"echo\",\"display_name\":\"Echo\",\"language\":\"echo\"}},\"nbformat\":4,\"nbformat_minor\":5}"
)).unwrap();
client.save_contents("demo.ipynb", ContentModel {
    path: "demo.ipynb".to_string(),
    content: Content::Notebook(nb),
    created: String::new(),
    last_modified: String::new(),
}).unwrap();

// open a session (notebook metadata locks in the "echo" kernel), then execute
let session = client.open_session("demo.ipynb", None).unwrap();
assert_eq!(session.kernel.name, "echo");
let info = client.kernel_info(&session.kernel.id).unwrap();
assert_eq!(info.envelope.header.msg_type, msg::KERNEL_INFO_REPLY);

let outcome = client.execute(&session.kernel.id, "hello client", "code-0001", &session.id).unwrap();
assert_eq!(outcome.reply.envelope.header.msg_type, msg::EXECUTE_REPLY);
let stream = outcome.outputs.iter().find(|m| m.envelope.header.msg_type == msg::STREAM).unwrap();
let content = stream.envelope.content.reflect_as_any().downcast_ref::<EntityMap>().unwrap();
assert_eq!(content.get_str("text"), Some("echo: hello client"));
```
