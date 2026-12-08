# Examples — `md-router-kernel` (Rust)

Module crate: `dyn-rt-md-router-kernel` (`libs/rust/runtime/md-router-kernel`).
The dyn-rt **router kernel**: registered in the jupyter-server as the single
`dynrt` kernelspec, it proxies each code cell to an ordinary server kernel
selected by the first `dynrt.md-router-kernel.config` snippet in the cell's markdown
(ADR 0018/0019). Downstream kernels are normal `KernelBackend`s — the server
can also bind them to a session directly. See
[jupyter-server.md](jupyter-server.md) and [jupyter-client.md](jupyter-client.md)
for the surrounding runtime.

Every snippet below was executed against the current code.

## The cell format: first config snippet routes, rest passes through

````text
```toml dynrt.md-router-kernel.config
name = "echo"
```

```toml dynrt.echo
hello router
```
````

- Info-string tag `dynrt.md-router-kernel.config` (format token first: `toml`, or
  `json`/`yaml` via crate features). Only the FIRST such snippet counts.
- Config is a kernelspec superset: `name`, plus `tags` / `capabilities`
  matched against spec metadata when no exact name matches.
- The original message (full markdown) is forwarded untouched, stamped with
  `dynrt.proxied_by` / `dynrt.proxy_chain` in the envelope metadata (loop
  guard). Routing to the `dynrt` spec itself is refused.

## Compose a server with the router + one downstream kernel

```rust
use dyn_rt_jupyter_client::adapters::client::inprocess::InProcessTransport;
use dyn_rt_jupyter_client::application::client::JupyterClient;
use dyn_rt_jupyter_protocol::adapters::nbformat::serde_json::SerdeJsonNotebookCodec;
use dyn_rt_jupyter_protocol::domain::{NotebookCodec, msg};
use dyn_rt_jupyter_server::domain::server::{
    Content, ContentModel, KernelBackend, KernelInfo, KernelReply, KernelSpec, LanguageInfo,
    ExecutionContext,
};
use dyn_rt_jupyter_server::error::ServerError;
use dyn_rt_jupyter_protocol::application::{parse_execute_request, reply_envelope};
use dyn_rt_jupyter_protocol::domain::{Channel, Message};
use dyn_rt_md_router_kernel::adapters::kernel::{MdRouterKernelProvisioner, compose_in_process_server};
use dyn_rt_md_router_kernel::application::kernel::extract_cell;
use dyn_rt_comrak_markdown::adapters::comrak::ComrakParser;
use dyn_rt_reflect::{EntityMap, Reflect, box_reflect, entity_map};

// a downstream kernel: parses the cell markdown itself, streams the dynrt.echo payload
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
        let parser = ComrakParser::new();
        let cell = extract_cell(&parser, &exec.code).unwrap();
        let text = cell.instructions.iter().find(|d| d.key == "echo").map(|d| d.value.clone()).unwrap();
        let stream = Message {
            envelope: reply_envelope(&request.envelope, msg::STREAM, box_reflect(entity_map! {
                "name" => "stdout".to_string(),
                "text" => format!("echo says: {text}\n"),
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

let provisioner = MdRouterKernelProvisioner::new();
provisioner.register_kernel(
    KernelSpec {
        name: "echo".to_string(),
        display_name: "Echo".to_string(),
        language: "echo".to_string(),
        metadata: entity_map! { "tags" => vec!["demo".to_string()] },
    },
    || Box::new(EchoKernel),
);
let server = compose_in_process_server(provisioner); // wires the router into the server
let client = JupyterClient::new(InProcessTransport::new(server), "client-session", "tester");
```

## Execute a directive cell through the client

````rust
# // (setup as above)
# use dyn_rt_jupyter_client::adapters::client::inprocess::InProcessTransport;
# use dyn_rt_jupyter_client::application::client::JupyterClient;
# use dyn_rt_jupyter_protocol::adapters::nbformat::serde_json::SerdeJsonNotebookCodec;
# use dyn_rt_jupyter_protocol::domain::{NotebookCodec, msg};
# use dyn_rt_jupyter_server::domain::server::{Content, ContentModel, KernelBackend, KernelInfo, KernelProvisioner, KernelReply, KernelSpec, LanguageInfo, ExecutionContext};
# use dyn_rt_jupyter_server::error::ServerError;
# use dyn_rt_jupyter_protocol::application::{parse_execute_request, reply_envelope};
# use dyn_rt_jupyter_protocol::domain::{Channel, Message};
# use dyn_rt_md_router_kernel::adapters::kernel::{MdRouterKernelProvisioner, compose_in_process_server};
# use dyn_rt_md_router_kernel::application::kernel::extract_cell;
# use dyn_rt_comrak_markdown::adapters::comrak::ComrakParser;
# use dyn_rt_reflect::{EntityMap, Reflect, box_reflect, entity_map};
# struct EchoKernel;
# impl KernelBackend for EchoKernel {
#     fn info(&self) -> KernelInfo { unimplemented!() }
#     fn handle(&mut self, _r: &Message, _c: &ExecutionContext) -> Result<KernelReply, ServerError> { unimplemented!() }
#     fn interrupt(&mut self) -> Result<(), ServerError> { Ok(()) }
#     fn shutdown(&mut self, _r: bool) -> Result<(), ServerError> { Ok(()) }
# }
# let provisioner = MdRouterKernelProvisioner::new();
# provisioner.register_kernel(KernelSpec { name: "echo".to_string(), display_name: "Echo".to_string(), language: "echo".to_string(), metadata: entity_map! { "tags" => vec!["demo".to_string()] } }, || Box::new(EchoKernel));
# let server = compose_in_process_server(provisioner);
# let client = JupyterClient::new(InProcessTransport::new(server), "client-session", "tester");
// a notebook whose kernelspec is the router
let codec = SerdeJsonNotebookCodec;
let nb = codec.from_json(concat!(
    "{\"cells\":[],\"metadata\":{\"kernelspec\":{\"name\":\"dynrt\",\"display_name\":\"dyn-rt\",\"language\":\"markdown\"}},\"nbformat\":4,\"nbformat_minor\":5}"
)).unwrap();
client.save_contents("demo.ipynb", ContentModel {
    path: "demo.ipynb".to_string(),
    content: Content::Notebook(nb),
    created: String::new(),
    last_modified: String::new(),
}).unwrap();

let session = client.open_session("demo.ipynb", None).unwrap();
assert_eq!(session.kernel.name, "dynrt"); // the router kernel

// the cell: first dynrt.md-router-kernel.config snippet routes to "echo"
let code = "```toml dynrt.md-router-kernel.config\nname = \"echo\"\n```\n\n```toml dynrt.echo\nhello router\n```\n";
let outcome = client.execute(&session.kernel.id, code, "code-0001", &session.id).unwrap();
let stream = outcome.outputs.iter().find(|m| m.envelope.header.msg_type == msg::STREAM).unwrap();
let content = stream.envelope.content.reflect_as_any().downcast_ref::<EntityMap>().unwrap();
assert_eq!(content.get_str("text"), Some("echo says: hello router\n"));

// the downstream kernel is a normal server kernel: now running, and directly session-bindable
let mut names: Vec<String> = client.list_kernels().unwrap().iter().map(|k| k.name.clone()).collect();
names.sort();
assert_eq!(names, vec!["dynrt", "echo"]);
````

## Routing by tags / capabilities, and the loop guards

````rust
# use dyn_rt_md_router_kernel::application::kernel::{extract_cell, kernel_request_of, parse_kernel_config, select_spec};
# use dyn_rt_comrak_markdown::adapters::comrak::ComrakParser;
# use dyn_rt_jupyter_server::domain::server::KernelSpec;
# use dyn_rt_reflect::entity_map;
let parser = ComrakParser::new();

// tags instead of a name: matched against spec metadata.tags
let cell = extract_cell(&parser, "```toml dynrt.md-router-kernel.config\ntags = [\"demo\"]\n```\n").unwrap();
let raw = cell.kernel_request.as_ref().unwrap();
let config = parse_kernel_config(&raw.format, &raw.raw).unwrap();
let request = kernel_request_of(&*config, &raw.format, &raw.raw).unwrap();
let specs = vec![KernelSpec {
    name: "echo".to_string(),
    display_name: "Echo".to_string(),
    language: "echo".to_string(),
    metadata: entity_map! { "tags" => vec!["demo".to_string()] },
}];
assert_eq!(select_spec(&specs, &request).as_deref(), Some("echo"));

// only the FIRST config snippet counts
let cell = extract_cell(&parser, "```toml dynrt.md-router-kernel.config\nname = \"first\"\n```\n```toml dynrt.md-router-kernel.config\nname = \"second\"\n```\n").unwrap();
assert!(cell.kernel_request.as_ref().unwrap().raw.contains("first"));
assert!(cell.instructions.is_empty()); // the second same-tag block is ignored
````
