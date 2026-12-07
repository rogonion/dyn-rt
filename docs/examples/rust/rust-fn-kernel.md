# Examples — `rust-fn-kernel` (Rust)

Module crate: `dyn-rt-rust-fn-kernel` (`libs/rust/runtime/rust-fn-kernel`). An
ordinary `KernelBackend` with kernelspec **`rust-fn`** that executes registered
rust functions named by `dynrt.rust-fn-kernel.invoke` snippets in code cells.
Reachable two ways via the plain server ports: a session binds `rust-fn`
directly, or the [md-router-kernel](md-router-kernel.md) routes a cell whose
first `dynrt.md-router-kernel.config` names it.

Every snippet below was executed against the current code.

## The FnRegistry: standalone, Arc-shared, externally manageable

```rust
use std::sync::Arc;
use dyn_rt_reflect::{EntityMap, Reflect, box_reflect, entity_map};
use dyn_rt_rust_fn_kernel::application::kernel::{FnRegistry, RustFnKernel};
use dyn_rt_rust_fn_kernel::error::RustFnError;

let registry = Arc::new(FnRegistry::new());
registry.register("add", |args: &EntityMap| {
    Ok(box_reflect(
        args.get_i64("a").ok_or(RustFnError::ArgError { message: "missing a".into() })?
            + args.get_i64("b").ok_or(RustFnError::ArgError { message: "missing b".into() })?,
    ))
});

// the kernel only reads the registry at execution time...
let kernel = RustFnKernel::new(Some(registry.clone()));
// ...but registry() hands out the Arc for external management (also works for
// a default-internal registry created with RustFnKernel::new(None))
kernel.registry().register("extra", |_args: &EntityMap| Ok(box_reflect(1i64)));
assert!(kernel.registry().contains("extra"));

// any number of kernel instances can share one registry
let other = RustFnKernel::new(Some(registry.clone()));
assert!(other.registry().contains("add"));

// registry ops: register / remove / merge / call / contains / names / len
let snapshot = FnRegistry::new();
snapshot.register("only-in-snapshot", |_args: &EntityMap| Ok(box_reflect(0i64)));
assert!(registry.merge(&snapshot) >= 1);
assert!(registry.remove("only-in-snapshot"));

// direct in-process call — the RAW reflect value, no protocol wrapping
let value = kernel.invoke("add", &entity_map! { "a" => 40i64, "b" => 2i64 }).unwrap();
assert_eq!(value.reflect_as_any().downcast_ref::<i64>(), Some(&42));
```

## Parse + resolve an invoke snippet (value and invocation args)

````text
```toml dynrt.rust-fn-kernel.invoke
fn_name = "shout"

[arguments.text]
type = "invocation"        # native value produced by calling another registered fn
fn_name = "greet"

[arguments.text.arguments.name]
type = "value"
value = "ada"
```
````

```rust
use dyn_rt_rust_fn_kernel::application::kernel::{parse_invoke, resolve_invoke};
# use std::sync::Arc;
# use dyn_rt_reflect::{EntityMap, box_reflect};
# use dyn_rt_rust_fn_kernel::application::kernel::FnRegistry;
# let registry = Arc::new(FnRegistry::new());
# registry.register("greet", |args: &EntityMap| Ok(box_reflect(format!("hello {}", args.get_str("name").unwrap_or("world")))));
# registry.register("shout", |args: &EntityMap| Ok(box_reflect(format!("{}!", args.get_str("text").unwrap_or("").to_uppercase()))));

let payload = "fn_name = \"shout\"\n[arguments.text]\ntype = \"invocation\"\nfn_name = \"greet\"\n[arguments.text.arguments.name]\ntype = \"value\"\nvalue = \"ada\"\n";
let spec = parse_invoke("toml", payload).unwrap();
let (fn_name, args) = resolve_invoke(&spec, &registry).unwrap();
// args are NATIVE reflect values (the invocation arg called greet("ada"))
let out = registry.call(&fn_name, &args).unwrap();
assert_eq!(out.reflect_stable_string(), "HELLO ADA!");
```

## Composed server: router + rust-fn, driven by a client

````rust
use dyn_rt_jupyter_client::adapters::client::inprocess::InProcessTransport;
use dyn_rt_jupyter_client::application::client::JupyterClient;
use dyn_rt_jupyter_protocol::adapters::nbformat::serde_json::SerdeJsonNotebookCodec;
use dyn_rt_jupyter_protocol::domain::{NotebookCodec, msg};
use dyn_rt_jupyter_server::domain::server::{Content, ContentModel};
use dyn_rt_md_router_kernel::adapters::kernel::{MdRouterKernelProvisioner, compose_in_process_server};
use dyn_rt_rust_fn_kernel::adapters::kernel::register_on;
use dyn_rt_rust_fn_kernel::application::kernel::FnRegistry;
use dyn_rt_reflect::{EntityMap, Reflect, box_reflect};
use std::sync::Arc;

# let registry = Arc::new(FnRegistry::new());
# registry.register("add", |args: &EntityMap| Ok(box_reflect(args.get_i64("a").unwrap() + args.get_i64("b").unwrap())));
let provisioner = MdRouterKernelProvisioner::new();
register_on(&provisioner, registry); // serves spec "rust-fn" alongside "dynrt"
let server = compose_in_process_server(provisioner);
let client = JupyterClient::new(InProcessTransport::new(server), "client-session", "tester");

// a notebook whose kernelspec is the router kernel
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
assert_eq!(session.kernel.name, "dynrt"); // the router

// the cell: first config snippet routes to rust-fn, invoke snippet calls add(2,3)
let code = "```toml dynrt.md-router-kernel.config\nname = \"rust-fn\"\n```\n\n```toml dynrt.rust-fn-kernel.invoke\nfn_name = \"add\"\n\n[arguments.a]\ntype = \"value\"\nvalue = 2\n\n[arguments.b]\ntype = \"value\"\nvalue = 3\n```\n";
let outcome = client.execute(&session.kernel.id, code, "code-0001", &session.id).unwrap();
assert_eq!(outcome.reply.envelope.header.msg_type, msg::EXECUTE_REPLY);
let er = outcome.outputs.iter().find(|m| m.envelope.header.msg_type == "execute_result").unwrap();
let content = er.envelope.content.reflect_as_any().downcast_ref::<EntityMap>().unwrap();
let data = dyn_rt_reflect::as_map(content.get("data").unwrap()).unwrap();
let text = data
    .reflect_get(&box_reflect("text/plain".to_string()))
    .and_then(|v| v.reflect_scalar_string())
    .unwrap();
assert_eq!(text, "5"); // add(2, 3), rendered via reflect_stable_string
````

## Litmus test: bind `rust-fn` directly as a session kernel

````rust
# use dyn_rt_jupyter_client::adapters::client::inprocess::InProcessTransport;
# use dyn_rt_jupyter_client::application::client::JupyterClient;
# use dyn_rt_jupyter_protocol::adapters::nbformat::serde_json::SerdeJsonNotebookCodec;
# use dyn_rt_jupyter_protocol::domain::NotebookCodec;
# use dyn_rt_jupyter_server::domain::server::{Content, ContentModel};
# use dyn_rt_md_router_kernel::adapters::kernel::{MdRouterKernelProvisioner, compose_in_process_server};
# use dyn_rt_rust_fn_kernel::adapters::kernel::register_on;
# use dyn_rt_rust_fn_kernel::application::kernel::FnRegistry;
# use dyn_rt_reflect::{EntityMap, Reflect, box_reflect};
# use std::sync::Arc;
# let registry = Arc::new(FnRegistry::new());
# registry.register("add", |args: &EntityMap| Ok(box_reflect(args.get_i64("a").unwrap() + args.get_i64("b").unwrap())));
# let provisioner = MdRouterKernelProvisioner::new();
# register_on(&provisioner, registry);
# let server = compose_in_process_server(provisioner);
# let client = JupyterClient::new(InProcessTransport::new(server), "client-2", "tester");
// notebook metadata locks in rust-fn directly — no router involved
let codec = SerdeJsonNotebookCodec;
client.save_contents("d.ipynb", ContentModel {
    path: "d.ipynb".to_string(),
    content: Content::Notebook(codec.from_json(concat!(
        "{\"cells\":[],\"metadata\":{\"kernelspec\":{\"name\":\"rust-fn\",\"display_name\":\"Rust fn\",\"language\":\"rust\"}},\"nbformat\":4,\"nbformat_minor\":5}"
    )).unwrap()),
    created: String::new(),
    last_modified: String::new(),
}).unwrap();
let session = client.open_session("d.ipynb", None).unwrap();
assert_eq!(session.kernel.name, "rust-fn");

let code = "```toml dynrt.rust-fn-kernel.invoke\nfn_name = \"add\"\n[arguments.a]\ntype = \"value\"\nvalue = 40\n[arguments.b]\ntype = \"value\"\nvalue = 2\n```\n";
let outcome = client.execute(&session.kernel.id, code, "code-0001", &session.id).unwrap();
let content = outcome.reply.envelope.content.reflect_as_any().downcast_ref::<EntityMap>().unwrap();
assert_eq!(content.get_str("status"), Some("ok"));
````
