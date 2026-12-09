# Examples — `md-uri-router-kernel` (Rust)

Module crate: `dyn-rt-md-uri-router-kernel` (`libs/rust/runtime/md-uri-router-kernel`).
The dyn-rt **URI router kernel** (`dynrt` kernelspec): a markdown kernel that
routes each code cell to an ordinary server kernel by matching the first
un-stamped directive's absolute URI + format token against a
`UriKernelRegistry` (patterns via `dyn-rt-uri-matcher`). No kernel-config
directive exists — the URI + code format are the kernel config. Per request the
router only: extracts the cell's directives, finds the kernel, stamps the routed
directive in-band (html-comment boundary + pure-URI stamp), re-renders the cell,
caches the parsed directives in the envelope metadata, and forwards the whole
message downstream.

Every snippet below was executed against the current code.

## Register kernels by uri pattern, by format, or both

```rust
use std::sync::Arc;
use dyn_rt_md_uri_router_kernel::application::kernel::PatternUriKernelRegistry;
use dyn_rt_md_uri_router_kernel::domain::kernel::UriKernelRegistry;
use dyn_rt_uri::application::parse;
use dyn_rt_uri::domain::UriReference;

fn uri(input: &str) -> dyn_rt_uri::Uri {
    match parse(input).unwrap() {
        UriReference::Absolute(u) => u,
        _ => panic!("absolute"),
    }
}

let registry = Arc::new(PatternUriKernelRegistry::new());
// by uri pattern (uri-matcher; ** = any depth). A pattern with only
// authority+path accepts ANY query/fragment (wildcard):
registry.register_uri("dynrt://rust-fn-kernel/**", "rust-fn").unwrap();
// by format only:
registry.register_format("yaml", "yaml-kernel").unwrap();
// both dimensions: AND across (uri pattern AND format of the SAME directive):
registry.register(&["dynrt://ast/**"], &["toml"], "ast").unwrap();

assert_eq!(registry.find(&uri("dynrt://rust-fn-kernel/invoke?op=run#x"), "toml").as_deref(), Some("rust-fn"));
assert_eq!(registry.find(&uri("dynrt://anything/note"), "yaml").as_deref(), Some("yaml-kernel"));
assert_eq!(registry.find(&uri("dynrt://ast/inspect"), "toml").as_deref(), Some("ast"));
assert_eq!(registry.find(&uri("dynrt://ast/inspect"), "json"), None); // format mismatch
assert_eq!(registry.find(&uri("dynrt://other/x"), "toml"), None);
```

## The router kernel: override-able registry, in-band stamping, hop-on-return

```rust
use std::sync::Arc;
use dyn_rt_md_uri_router_kernel::application::kernel::{
    PatternUriKernelRegistry, first_unstamped, stamped_directives,
};
use dyn_rt_md_uri_router_kernel::domain::kernel::UriKernelRegistry;
use dyn_rt_md_directive::application::extract;

// a registry shared with the kernel (the kernel exposes registry()/set_registry()
// to read or override it wholesale)
let registry: Arc<dyn UriKernelRegistry> = Arc::new(PatternUriKernelRegistry::new());
registry.register_uri("dynrt://echo/**", "echo").unwrap();

// three backticks, written as unicode escapes so this doc's own fences stay intact
const F: &str = "\u{60}\u{60}\u{60}";
let cell = format!("{F}toml dynrt://echo/run\none\n{F}\n\n{F}json dynrt://ast/inspect\n{{}}\n{F}\n");
let set = extract(&cell).unwrap();
assert_eq!(first_unstamped(&set).unwrap().uri.to_uri_string(), "dynrt://echo/run");
// after the router stamps the first directive, the next un-stamped one is ast;
// stamped_directives() yields each stamp paired with its target + chain
assert_eq!(stamped_directives(&set).count(), 0); // nothing stamped yet
```

## Compose a full in-process server and route a notebook cell

```rust
use dyn_rt_jupyter_protocol::domain::{Channel, Message, msg};
use dyn_rt_jupyter_server::domain::server::{
    ExecutionContext, KernelBackend, KernelInfo, KernelProvisioner, KernelReply, KernelSpec,
    LanguageInfo,
};
use dyn_rt_jupyter_server::error::ServerError;
use dyn_rt_md_uri_router_kernel::adapters::kernel::{
    MdUriRouterKernelProvisioner, compose_in_process_server,
};
use dyn_rt_md_uri_router_kernel::domain::kernel::UriKernelRegistry;
use dyn_rt_reflect::{EntityMap, entity_map};

// a minimal downstream kernel backend
struct MyEchoKernel;
impl KernelBackend for MyEchoKernel {
    fn info(&self) -> KernelInfo {
        KernelInfo {
            protocol_version: "5.4".to_string(),
            implementation: "echo".to_string(),
            language_info: LanguageInfo {
                name: "echo".to_string(),
                version: "0".to_string(),
                mimetype: "text/plain".to_string(),
                file_extension: ".echo".to_string(),
            },
            banner: "echo".to_string(),
        }
    }
    fn handle(&mut self, _r: &Message, _c: &ExecutionContext) -> Result<KernelReply, ServerError> {
        Ok(KernelReply { reply: None, broadcasts: Vec::new() })
    }
    fn interrupt(&mut self) -> Result<(), ServerError> { Ok(()) }
    fn shutdown(&mut self, _restart: bool) -> Result<(), ServerError> { Ok(()) }
}

let provisioner = MdUriRouterKernelProvisioner::new();
provisioner
    .register_kernel(
        KernelSpec {
            name: "echo".to_string(),
            display_name: "Echo".to_string(),
            language: "echo".to_string(),
            // spec metadata seeds the shared registry: the router routes any
            // dynrt://echo/** toml directive to the echo kernel
            metadata: entity_map! {
                "uri_patterns" => vec!["dynrt://echo/**".to_string()],
                "formats" => vec!["toml".to_string()],
            },
        },
        || Box::new(MyEchoKernel),
    )
    .unwrap();
// the seeded registry is directly inspectable/extendable:
let uri = match dyn_rt_uri::application::parse("dynrt://echo/run").unwrap() {
    dyn_rt_uri::domain::UriReference::Absolute(u) => u,
    _ => panic!(),
};
assert_eq!(provisioner.registry().find(&uri, "toml").as_deref(), Some("echo"));

let specs = provisioner.list_specs().unwrap();
assert!(specs.iter().any(|s| s.name == "dynrt"));
let _server = compose_in_process_server(provisioner);
// open a session on a notebook whose kernelspec is "dynrt", then execute a cell
// whose first fence is a toml block tagged dynrt://echo/run — the router
// forwards it (stamped) to the echo server kernel.
let _ = (Channel::Shell, msg::EXECUTE_REQUEST, EntityMap::new());
```

## Stamp helpers for downstream kernels

```rust
use dyn_rt_md_directive::application::extract;
use dyn_rt_md_uri_router_kernel::application::kernel::{
    all_stamped, stamp_chains, stamped_directives, strip_stamped, unstamped,
};
use dyn_rt_comrak_markdown::adapters::comrak::ComrakParser;

const F: &str = "\u{60}\u{60}\u{60}";
let stamped_cell = format!(
    "<!--dynrt-stamp-start-->\n{F}toml dynrt://echo/run\none\n{F}\n\n{F}text dynrt://md-uri-router-kernel/proxied-by?chain=inst-1&target=dynrt://echo/run\n{F}\n<!--dynrt-stamp-end-->\n\n{F}json dynrt://ast/inspect\n{{}}\n{F}\n"
);
let set = extract(&stamped_cell).unwrap();
assert_eq!(stamped_directives(&set).count(), 1);
assert_eq!(stamp_chains(&set), vec![vec!["inst-1".to_string()]]);
assert!(!all_stamped(&set));
assert_eq!(unstamped(&set).next().unwrap().uri.to_uri_string(), "dynrt://ast/inspect");
// strip the stamped section and re-render the rest:
let stripped = strip_stamped(&ComrakParser::new(), &stamped_cell).unwrap();
assert!(!stripped.contains("dynrt-stamp"));
assert!(!stripped.contains("dynrt://echo/run"));
assert!(stripped.contains("dynrt://ast/inspect"));
```
