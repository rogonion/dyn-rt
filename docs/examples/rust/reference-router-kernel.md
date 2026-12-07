# Examples — `reference-router-kernel` (Rust)

Module crate: `dyn-rt-reference-router-kernel` (`libs/rust/runtime/reference-router-kernel`). An ordinary `KernelBackend` with kernelspec **`reference-router`** that is a router by lookup: a cell's `dynrt.reference-router-kernel.lookup` snippet names a reference db type and an `op` (`resolve` default | `run`), and the provider-params snippet `dynrt.reference-router-kernel.lookup.<db_type>` is handed raw to the selected provider (the bundled jsonpath provider matches `key` against `JsonPathRegistry` patterns). `op = "run"` re-routes the referenced code/cell to its kernel through the server's router, execution flags untouched. Reachable two ways: a session binds `reference-router` directly, or the [md-router-kernel](md-router-kernel.md) routes a cell whose config names it.

Every snippet below was executed against the current code.

## The ReferenceRegistry + jsonpath provider

````rust
use std::sync::Arc;
use dyn_rt_jsonpath_reference_provider::JsonPathReferenceIndex;
use dyn_rt_reference_router_kernel::application::kernel::ReferenceRegistry;
use dyn_rt_reference_router_kernel::domain::kernel::Reference;

let index = Arc::new(JsonPathReferenceIndex::new());
index
    .register(
        "$.refs.add",
        Reference {
            kernel: Some("rust-fn".to_string()),
            code: Some("```toml dynrt.rust-fn-kernel.invoke\nfn_name = \"add\"\n...\n```\n".to_string()),
            ..Default::default()
        },
    )
    .unwrap();
assert_eq!(index.keys(), vec!["$.refs.add".to_string()]);

let registry = Arc::new(ReferenceRegistry::new());
registry.register_provider(index.clone());
assert_eq!(registry.db_types(), vec!["jsonpath".to_string()]);

// resolve within the ENTIRE raw cell markdown through the provider
let cell = "```toml dynrt.reference-router-kernel.lookup\nreference_db_type = \"jsonpath\"\n```\n\n```toml dynrt.jsonpath-reference-provider.lookup\nkey = \"$.refs.add\"\n```\n";
let hit = registry.resolve("jsonpath", cell).unwrap().unwrap();
assert_eq!(hit.kernel.as_deref(), Some("rust-fn"));
let other = cell.replace("$.refs.add", "$.refs.missing");
assert!(registry.resolve("jsonpath", &other).unwrap().is_none());
assert!(registry.resolve("sparql", cell).is_err()); // unregistered db type
````

## Parse a lookup cell

````text
```toml dynrt.reference-router-kernel.lookup   # the only snippet the ROUTER reads
reference_db_type = "jsonpath"
op = "run"
```

```toml dynrt.jsonpath-reference-provider.lookup   # the provider's OWN tag, same raw code
key = "$.refs.add"
```
````

The router passes the **entire raw cell markdown** to the provider's `find(code)`; the provider recognizes its own tag in it.

````rust
use dyn_rt_comrak_markdown::adapters::comrak::ComrakParser;
use dyn_rt_reference_router_kernel::application::kernel::parse_lookup;

let parser = ComrakParser::new();
let code = "```toml dynrt.reference-router-kernel.lookup\nreference_db_type = \"jsonpath\"\nop = \"run\"\n```\n\n```toml dynrt.jsonpath-reference-provider.lookup\nkey = \"$.refs.add\"\n```\n";
let request = parse_lookup(&parser, code, None).unwrap();
assert_eq!(request.db_type, "jsonpath");
assert_eq!(request.op, "run");
assert_eq!(request.code, code); // the FULL raw markdown is kept for the provider

// no reference_db_type: the kernel's default db fills in (or NoDefaultDb)
let code_default = "```toml dynrt.reference-router-kernel.lookup\n```\n\n```toml dynrt.jsonpath-reference-provider.lookup\nkey = \"$.refs.add\"\n```\n";
assert!(parse_lookup(&parser, code_default, None).is_err());
let request = parse_lookup(&parser, code_default, Some("jsonpath")).unwrap();
assert_eq!(request.db_type, "jsonpath");
assert_eq!(request.op, "resolve"); // default op
````

## Composed server: router + rust-fn + reference-router, driven by a client

````rust
use std::sync::Arc;
use dyn_rt_jupyter_client::adapters::client::inprocess::InProcessTransport;
use dyn_rt_jupyter_client::application::client::JupyterClient;
use dyn_rt_jupyter_protocol::adapters::nbformat::serde_json::SerdeJsonNotebookCodec;
use dyn_rt_jupyter_protocol::domain::{NotebookCodec, msg};
use dyn_rt_jupyter_server::domain::server::{Content, ContentModel};
use dyn_rt_md_router_kernel::adapters::kernel::{MdRouterKernelProvisioner, compose_in_process_server};
use dyn_rt_reference_router_kernel::adapters::kernel::{ReferenceRouterProvisioner, register_on};
use dyn_rt_jsonpath_reference_provider::JsonPathReferenceIndex;
use dyn_rt_reference_router_kernel::application::kernel::ReferenceRegistry;
use dyn_rt_reference_router_kernel::domain::kernel::Reference;
use dyn_rt_rust_fn_kernel::adapters::kernel::register_on as register_fn_on;
use dyn_rt_rust_fn_kernel::application::kernel::FnRegistry;
use dyn_rt_reflect::{EntityMap, Reflect, box_reflect};

// the fn side: one registered function
let fn_registry = Arc::new(FnRegistry::new());
fn_registry.register("add", |args: &EntityMap| {
    Ok(box_reflect(args.get_i64("a").unwrap() + args.get_i64("b").unwrap()))
});

// the reference side: $.refs.add -> inline invoke code for rust-fn
let index = Arc::new(JsonPathReferenceIndex::new());
index
    .register(
        "$.refs.add",
        Reference {
            kernel: Some("rust-fn".to_string()),
            code: Some("```toml dynrt.rust-fn-kernel.invoke\nfn_name = \"add\"\n\n[arguments.a]\ntype = \"value\"\nvalue = 2\n\n[arguments.b]\ntype = \"value\"\nvalue = 3\n```\n".to_string()),
            ..Default::default()
        },
    )
    .unwrap();
let rr_registry = Arc::new(ReferenceRegistry::new());
rr_registry.register_provider(index.clone());

let provisioner = MdRouterKernelProvisioner::new();
register_fn_on(&provisioner, fn_registry);
let rr = ReferenceRouterProvisioner::new(rr_registry, Some("jsonpath".to_string()));
register_on(&provisioner, rr.clone()); // serves spec "reference-router" alongside "dynrt"
let server = compose_in_process_server(provisioner);
rr.set_server(&server); // wire the server handles (router + contents) after compose

let client = JupyterClient::new(InProcessTransport::new(server), "client-session", "tester");
let codec = SerdeJsonNotebookCodec;
let nb = codec.from_json(concat!(
    "{\"cells\":[],\"metadata\":{\"kernelspec\":{\"name\":\"dynrt\",\"display_name\":\"dyn-rt\",\"language\":\"markdown\"}},\"nbformat\":4,\"nbformat_minor\":5}"
)).unwrap();
client.save_contents("demo.ipynb", ContentModel {
    path: "demo.ipynb".to_string(),
    content: Content::Notebook(nb.clone()),
    created: String::new(),
    last_modified: String::new(),
}).unwrap();

client.save_contents("direct.ipynb", ContentModel {
    path: "direct.ipynb".to_string(),
    content: Content::Notebook(nb.clone()),
    created: String::new(),
    last_modified: String::new(),
}).unwrap();

let session = client.open_session("demo.ipynb", None).unwrap();
assert_eq!(session.kernel.name, "dynrt"); // the router

// op = "run": the cell only carries the lookup; the referenced code runs on rust-fn
let run_code = "```toml dynrt.md-router-kernel.config\nname = \"reference-router\"\n```\n\n```toml dynrt.reference-router-kernel.lookup\nreference_db_type = \"jsonpath\"\nop = \"run\"\n```\n\n```toml dynrt.jsonpath-reference-provider.lookup\nkey = \"$.refs.add\"\n```\n";
let outcome = client.execute(&session.kernel.id, run_code, "code-run", &session.id).unwrap();
assert_eq!(outcome.reply.envelope.header.msg_type, msg::EXECUTE_REPLY);
let er = outcome.outputs.iter().find(|m| m.envelope.header.msg_type == "execute_result").unwrap();
let content = er.envelope.content.reflect_as_any().downcast_ref::<EntityMap>().unwrap();
let data = dyn_rt_reflect::as_map(content.get("data").unwrap()).unwrap();
let text = data
    .reflect_get(&box_reflect("text/plain".to_string()))
    .and_then(|v| v.reflect_scalar_string())
    .unwrap();
assert_eq!(text, "5"); // add(2, 3) — routed dynrt -> reference-router -> rust-fn

// op = "resolve" (default): the reference itself comes back as execute_result
let resolve_code = "```toml dynrt.md-router-kernel.config\nname = \"reference-router\"\n```\n\n```toml dynrt.reference-router-kernel.lookup\nreference_db_type = \"jsonpath\"\n```\n\n```toml dynrt.jsonpath-reference-provider.lookup\nkey = \"$.refs.add\"\n```\n";
let outcome = client.execute(&session.kernel.id, resolve_code, "code-resolve", &session.id).unwrap();
let er = outcome.outputs.iter().find(|m| m.envelope.header.msg_type == "execute_result").unwrap();
let content = er.envelope.content.reflect_as_any().downcast_ref::<EntityMap>().unwrap();
let data = dyn_rt_reflect::as_map(content.get("data").unwrap()).unwrap();
let text = data
    .reflect_get(&box_reflect("text/plain".to_string()))
    .and_then(|v| v.reflect_scalar_string())
    .unwrap();
assert!(text.contains("kernel:rust-fn"));

// a session can also bind reference-router directly — same KernelBackend port
// (one session per notebook path, so this uses a second notebook)
let direct = client
    .open_session("direct.ipynb", Some("reference-router".to_string()))
    .unwrap();
assert_eq!(direct.kernel.name, "reference-router");
let outcome = client.execute(&direct.kernel.id, run_code, "code-run-2", &direct.id).unwrap();
assert_eq!(
    outcome
        .outputs
        .iter()
        .find(|m| m.envelope.header.msg_type == "execute_result")
        .map(|m| {
            let c = m.envelope.content.reflect_as_any().downcast_ref::<EntityMap>().unwrap();
            dyn_rt_reflect::as_map(c.get("data").unwrap())
                .unwrap()
                .reflect_get(&box_reflect("text/plain".to_string()))
                .and_then(|v| v.reflect_scalar_string())
                .unwrap()
        }),
    Some("5".to_string())
);
````
