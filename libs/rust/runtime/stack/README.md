# dyn-rt-stack

The **composition root** of the dyn-rt runtime (ADR 0024). Every runtime piece —
`dyn-rt-jupyter-server`, `dyn-rt-jupyter-client`, `dyn-rt-md-uri-router-kernel`,
`dyn-rt-fn-kernel`, `dyn-rt-key-router-kernel` — is a single composite port with
a `Default*` adapter, so a program that needs the whole runtime
(manipulation-kernel, validator, converter, …) does not wire servers, clients
and kernels by hand: it takes a [`Stack`] and overrides any piece at
initialization.

Features:

- one **`Stack`** object = one `Arc<dyn Server>` + one `Arc<dyn Client>` + handles to the router provisioner and the fn / key-router registries — every part a port behind `Arc`, so any of them can be swapped
- **`compose_default_stack()`** — the full default wiring: in-process `DefaultJupyterServer` with the `dynrt` md-uri-router-kernel plus the `fn` and `key-router` specs registered and the router wired, the `manipulation.*` fns registered on the shared fn registry (dyn-rt-manipulation-kernel — no own spec), and a `DefaultJupyterClient` over an `InProcessTransport` on that server
- **`StackBuilder`** with an override seam per piece: `with_provisioner` (take over the kernel set), `with_server`, `with_client`, `with_fn_registry`, `with_key_registry`, `with_identity`
- registry handles on the stack (`fn_registry()`, `key_registry()`) so programs register functions and lookups on the SAME registries the launched kernels share, plus `fn_context()` — the shared session `FnContext` (set ctx values in-program; kernels see them)
- shared `.ipynb` fixtures (`libs/testdata/fn-kernel/`, `libs/testdata/key-router-kernel/`) drive the end-to-end tests through the stack's client

Use cases:

- the entry point for every "program" module: manipulation-kernel, validator, converter initialize a stack (defaults or overridden) and drive it through the jupyter client
- tests and examples: a full in-process dyn-rt runtime in three lines
- swapping one layer without rebuilding the rest: a wire client instead of in-process, a disk-backed contents service via `DefaultJupyterServer::with_parts`, a custom kernel instead of `fn`

## What it means to be a dyn-rt stack

A stack is not a new port — it is the composition of the existing ports, held
behind `Arc` so the pieces stay swappable:

```
Stack  (composition root — domain.rs)
├── Arc<dyn Server>                  jupyter-server composite port (ADR 0024)
│     └── DefaultJupyterServer<C, K>  default adapter, sub-ports overridable via with_parts
├── Arc<dyn Client>                  jupyter-client composite port (ADR 0024)
│     └── DefaultJupyterClient<InProcessTransport<Arc<dyn Server>>>
├── MdUriRouterKernelProvisioner     the `dynrt` spec + registered downstream specs (fn, key-router, …)
├── Arc<dyn FnRegistry>             shared by every launched fn-kernel
└── Arc<dyn LookupRegistry>         shared by every launched key-router-kernel
```

1. **Server** — the jupyter `Server` port (contents + sessions + kernel
   manager + provisioner). Default: in-process `DefaultJupyterServer`.
   Override: `with_server(Arc::new(my_server))`, or override only a sub-port by
   building `DefaultJupyterServer::with_parts(my_contents, my_kernels)`.
2. **Client** — the jupyter `Client` port (transport + identity). Default:
   `DefaultJupyterClient` over `InProcessTransport` on the stack's server.
   Override: `with_client(...)` for a wire transport, or only the transport by
   building `DefaultJupyterClient::new(my_transport, session, user)`.
3. **Kernels** — enter through the `KernelProvisioner`. Default: a
   `MdUriRouterKernelProvisioner` with `fn` and `key-router` registered, plus
   `register_manipulation` on the shared fn registry
   (`register_on`) and the router wired (`wire_router`). Override:
   `with_provisioner(p)` serves your provisioner as-is — register kernels on it
   yourself with the kernel crates' `register_on` helpers or
   `MdUriRouterKernelProvisioner::register_kernel`.
4. **Registries** — `fn_registry` / `key_registry` are `Arc`-shared with every
   launched kernel, so `register_fn` / lookup registration from the program is
   visible to cells executed through the stack. Override the registries
   themselves with `with_fn_registry` / `with_key_registry`.

## Contents

- [What it means to be a dyn-rt stack](#what-it-means-to-be-a-dyn-rt-stack)
- [dyn-rt-stack](#dyn-rt-stack)
  - [Contents](#contents)
  - [`src/domain.rs`](#srcdomainrs)
    - [`Stack`](#stack)
      - [example(s)](#examples)
  - [`src/application.rs`](#srcapplicationrs)
    - [`compose_default_stack`](#compose_default_stack)
    - [`StackBuilder`](#stackbuilder)
      - [example(s)](#examples-1)
  - [Setting up a stack, step by step](#setting-up-a-stack-step-by-step)

## `src/domain.rs`

The domain of the crate: the `Stack` type and its accessors. The crate has no
`application/` layer and no new ports of its own (the runtime-kernel rule: each
runtime piece is already a single "what it means to be X" port) — the stack only
composes them.

### `Stack`

- represents: a composed dyn-rt runtime — `server()` / `client()` return the
  `Arc`-cloned port handles; `router_provisioner()` / `fn_registry()` /
  `key_registry()` expose the kernel wiring and the shared registries
- purpose: the one object a program holds to drive the whole runtime; built by
  `compose_default_stack()` or `StackBuilder` (see `src/application.rs`)

#### example(s)

```rust
use dyn_rt_stack::compose_default_stack;

let stack = compose_default_stack();
let specs: Vec<String> = stack
    .client()
    .list_kernel_specs()
    .unwrap()
    .iter()
    .map(|s| s.name.clone())
    .collect();
assert!(specs.contains(&"dynrt".to_string()));
assert!(specs.contains(&"fn".to_string()));
assert!(specs.contains(&"key-router".to_string()));
assert!(stack.fn_registry().is_some());
assert!(stack.key_registry().is_some());
```

## `src/application.rs`

The default composition: `compose_default_stack()` (full defaults) and
`StackBuilder` (every piece overridable).

### `compose_default_stack`

- represents: `StackBuilder::new().build()` — the default wiring in one call
- also available as `Stack::default()`

### `StackBuilder`

- represents: the override seams, one per stack piece:
  - `with_provisioner(MdUriRouterKernelProvisioner)` — take over the kernel set; the default `fn`/`key-router` registration is skipped and your provisioner is served as-is
  - `with_fn_registry(Arc<dyn FnRegistry>)` / `with_key_registry(Arc<dyn LookupRegistry>)` — the registries shared with launched kernels (and exposed via `Stack`); with a custom provisioner, register the corresponding spec with these registries yourself
  - `with_server(Arc<dyn Server>)` — any server; the default client is then built over THIS server
  - `with_client(Arc<dyn Client>)` — any client (e.g. over a wire `ClientTransport`)
  - `with_identity(session, username)` — the default client's envelope identity
  - `build() -> Stack`

#### example(s)

Default stack driving a notebook cell end-to-end (register a fn on the shared
registry, save a notebook, open a session, execute a `dynrt://fn-kernel/invoke`
cell through the client):

````rust
use std::sync::Arc;
use dyn_rt_fn_kernel::domain::ctx::FnContext;
use dyn_rt_fn_kernel::domain::kernel::register_fn;
use dyn_rt_jupyter_server::domain::server::{Content, ContentModel};
use dyn_rt_reflect::{EntityMap, Reflect, box_reflect};
use dyn_rt_stack::compose_default_stack;

let stack = compose_default_stack();

// 1. register a fn on the registry every launched fn-kernel shares
let registry = stack.fn_registry().unwrap();
register_fn(registry.as_ref(), "add", |args: &EntityMap, _ctx: &FnContext| {
    let a = args.get("a").and_then(|v| v.reflect_scalar_i64()).unwrap_or(0);
    let b = args.get("b").and_then(|v| v.reflect_scalar_i64()).unwrap_or(0);
    Ok(box_reflect(a + b))
});

// 2. save a notebook and open a session (kernel defaults to `dynrt`)
let client = stack.client();
client.save_contents(
    "demo.ipynb",
    ContentModel {
        path: String::new(),
        content: Content::Notebook(dyn_rt_jupyter_server::empty_notebook()),
        created: String::new(),
        last_modified: String::new(),
    },
).unwrap();
let session = client.open_session("demo.ipynb", None).unwrap();

// 3. execute a cell carrying a dynrt://fn-kernel/invoke directive
let code = "```toml dynrt://fn-kernel/invoke\nfn_name = \"add\"\n\n[arguments.a]\ntype = \"value\"\nvalue = 20\n\n[arguments.b]\ntype = \"value\"\nvalue = 22\n```\n";
let outcome = client
    .execute(&session.kernel.id, code, "cell-1", &session.id)
    .unwrap();
assert_eq!(
    outcome.reply.envelope.content.reflect_as_any()
        .downcast_ref::<EntityMap>()
        .and_then(|c| c.get_str("status")),
    Some("ok")
);
````

Overriding the kernel set (custom provisioner — only the specs you register are
served) and the client (own identity) at initialization:

```rust
use std::sync::Arc;
use dyn_rt_fn_kernel::adapters::kernel::register_on as register_fn_on;
use dyn_rt_fn_kernel::adapters::registry::DefaultFnRegistry;
use dyn_rt_fn_kernel::domain::ctx::FnContext;
use dyn_rt_jupyter_client::DefaultJupyterClient;
use dyn_rt_jupyter_client::adapters::client::inprocess::InProcessTransport;
use dyn_rt_jupyter_client::domain::client::Client;
use dyn_rt_md_uri_router_kernel::adapters::kernel::{
    MdUriRouterKernelProvisioner, compose_in_process_server,
};
use dyn_rt_stack::StackBuilder;

// custom kernel set: a provisioner with only the fn spec
let provisioner = MdUriRouterKernelProvisioner::new();
register_fn_on(&provisioner, Arc::new(DefaultFnRegistry::new()), FnContext::new());

// custom client over its own in-process server, with its own identity
let server = compose_in_process_server(provisioner.clone());
let client: Arc<dyn Client> = Arc::new(DefaultJupyterClient::new(
    InProcessTransport::new(server),
    "custom-session",
    "custom-user",
));

let stack = StackBuilder::new()
    .with_provisioner(provisioner)
    .with_client(client)
    .build();

let mut names: Vec<String> = stack.client().list_kernel_specs().unwrap()
    .iter().map(|s| s.name.clone()).collect();
names.sort();
assert_eq!(names, vec!["dynrt".to_string(), "fn".to_string()]);
assert_eq!(stack.client().session(), "custom-session");
```

Overriding just the server's sub-ports (a custom contents service / kernel
manager) while keeping everything else default:

```rust
use std::sync::Arc;
use dyn_rt_jupyter_server::adapters::server::default_server::DefaultJupyterServer;
use dyn_rt_jupyter_server::adapters::server::{DefaultKernelManager, InMemoryContentsService};
use dyn_rt_jupyter_server::domain::server::Server;
use dyn_rt_md_uri_router_kernel::adapters::kernel::MdUriRouterKernelProvisioner;
use dyn_rt_stack::StackBuilder;

let provisioner = MdUriRouterKernelProvisioner::new();
// a DefaultJupyterServer with custom sub-ports, served as the stack's server
let server: Arc<dyn Server> = Arc::new(DefaultJupyterServer::with_parts(
    InMemoryContentsService::new(), // swap this for a disk-backed ContentsService
    DefaultKernelManager::new(Box::new(provisioner)),
));
let stack = StackBuilder::new().with_server(server.clone()).build();
assert!(Arc::ptr_eq(&stack.server(), &server));
```

## Setting up a stack, step by step

1. **Decide the kernel set** — default (`dynrt` router + `fn` + `key-router`)
   needs nothing; otherwise build a `MdUriRouterKernelProvisioner` and
   register specs on it (`register_on` from fn-kernel / key-router-kernel, or
   `register_kernel` for fully custom specs), then `StackBuilder::new().with_provisioner(p)`.
2. **Optionally override the registries** — `with_fn_registry(..)` /
   `with_key_registry(..)` to share YOUR registry handles with the launched
   kernels (they are also exposed as `stack.fn_registry()` / `stack.key_registry()`).
3. **Optionally override the server** — `with_server(Arc::new(my_server))`;
   for sub-port overrides use `DefaultJupyterServer::with_parts(contents, kernels)`.
4. **Optionally override the client** — `with_client(Arc::new(my_client))`;
   for a transport-only override build `DefaultJupyterClient::new(my_transport, session, user)`
   (`InProcessTransport` wraps any `Arc<dyn Server>`).
5. **Build** — `StackBuilder::new()....build()` or just `compose_default_stack()`.
6. **Drive it** — `stack.client()`: save a `.ipynb` (`save_contents`), `open_session(path, None)`
   (kernel defaults to `dynrt`), `execute(kernel_id, code, cell_id, session_id)`.
   Register fns/lookups beforehand via `stack.fn_registry()` / `stack.key_registry()`.
