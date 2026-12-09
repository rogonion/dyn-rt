# dyn-rt-jsonpath-router-kernel

A jupyter-server **middleware kernel** behind `dyn-rt-md-uri-router-kernel`
that resolves a `dynrt://jsonpath-router-kernel/lookup` directive's JSONPath
`key` against a shared `JsonPathRegistry<ResolvedDirective>`, injects the
resolved directive into the cell as a new un-stamped fence, and sends the
whole cell back to the `dynrt` router for the next hop. It never executes
cells itself — the stamp chain is the loop guard.

> Supersedes the old-generation `dyn-rt-jsonpath-reference-provider` /
> `dyn-rt-reference-router-kernel` pair (no ReferenceProvider port, no
> `reference_db_type` dispatch — the jsonpath IS the address).

Features:

- one op: `dynrt://jsonpath-router-kernel/lookup` with a body table carrying a string `key` (a JSONPath, e.g. `$.refs.add`)
- a standalone, `Arc`-shareable **`LookupRegistry`** = `JsonPathRegistry<ResolvedDirective>` (`register` / `remove` / `names` / `len` / `resolve`); resolution uses the jsonpath **lineage/score matching** (best pattern wins), so `$.refs.*` style wildcard patterns work alongside exact ones
- a **`ResolvedDirective`** (format + absolute-URI tag + body) is what a pattern points at — injected into the cell as a fresh un-stamped fence, so the `dynrt` router routes it on the next hop exactly like a hand-written directive
- routing back through the `KernelRouter` port (`wire_router` after composing the server) — the re-entrant hop starts a fresh router instance (jupyter-server's `kernel_id_for_name` handles the busy check-out)
- `JsonPathRouterProvisioner` (kernelspec `jsonpath-router`) + `register_on` to plug the spec into a `MdUriRouterKernelProvisioner` (its `uri_patterns` metadata seeds the router registry)

Use cases:

- a searchable "pointer table": canonical JSONPath keys -> the directive (cell snippet) that handles them, managed in-program and shared across kernel instances
- indirection in notebooks: a cell references `$.refs.add` instead of inlining the full `dynrt://rust-fn-kernel/invoke` directive — the schema/validation layer can register converters/validators per path this way
- composing multi-hop cells: lookup -> resolved directive -> leaf, all inside one code cell

## Kernel classification: middleware vs endpoint

This crate is a **middleware kernel**. dyn-rt's kernel classification grammar
has exactly two classes (a behavioral distinction, not a different port — both
implement the server's `KernelBackend`):

- **middleware kernels** never execute a cell. They transform the request —
  stamp / inject / rewrite the code cell, update envelope metadata — and pass
  it on, typically back to the `dynrt` router for the next hop. The stamp chain
  (`?chain=…`) is their loop guard and record of the middleware path.
  `dyn-rt-md-uri-router-kernel` is the canonical middleware (routing by URI
  pattern); this crate is another (reference resolution by JSONPath).
- **endpoint (leaf) kernels** execute the cell and produce the outputs:
  `execute_result` / `error` iopub broadcasts + the `execute_reply`. They never
  route — see `dyn-rt-rust-fn-kernel`.

Why the distinction matters: a middleware's contract is "return the same or an
updated message onward" (it may also short-circuit with a reply), while an
endpoint's contract is "produce execution outputs". Both are ordinary server
kernels — session-bound or proxied identically — so the router treats them
uniformly; only their behavior differs.

## Contents

- [dyn-rt-jsonpath-router-kernel](#dyn-rt-jsonpath-router-kernel)
  - [Kernel classification: middleware vs endpoint](#kernel-classification-middleware-vs-endpoint)
  - [Contents](#contents)
  - [Directives in code cells (`dyn-rt-md-directive`)](#directives-in-code-cells-dyn-rt-md-directive)
  - [All directives this kernel understands (full reference)](#all-directives-this-kernel-understands-full-reference)
    - [`/lookup` — resolve a JSONPath key to a directive](#lookup--resolve-a-jsonpath-key-to-a-directive)
    - [Error expectations](#error-expectations)
  - [`src/domain/kernel.rs`](#srcdomainkernelrs)
    - [`KERNEL_AUTHORITY`, `LOOKUP_URI`](#kernel_authority-lookup_uri)
    - [`ResolvedDirective`](#resolveddirective)
      - [example(s)](#examples)
  - [`src/application/kernel/registry.rs`](#srcapplicationkernelregistryrs)
    - [`LookupRegistry`](#lookupregistry)
      - [example(s)](#examples-1)
  - [`src/application/kernel/lookup.rs`](#srcapplicationkernellookuprs)
    - [`find_lookup_directive`, `is_lookup`](#find_lookup_directive-is_lookup)
    - [`parse_lookup_key`, `resolve_lookup`](#parse_lookup_key-resolve_lookup)
    - [`inject_directive`](#inject_directive)
      - [example(s)](#examples-2)
  - [`src/application/kernel/jsonpath_router_kernel.rs`](#srcapplicationkerneljsonpath_router_kernelrs)
    - [`JsonPathRouterKernel`](#jsonpathrouterkernel)
      - [example(s)](#examples-3)
  - [`src/adapters/kernel.rs`](#srcadapterskernelrs)
    - [`JSONPATH_ROUTER_SPEC_NAME`, `JSONPATH_ROUTER_URI_PATTERN`](#jsonpath_router_spec_name-jsonpath_router_uri_pattern)
    - [`JsonPathRouterProvisioner`](#jsonpathrouterprovisioner)
    - [`register_on`, `wire_router`](#register_on-wire_router)
      - [example(s)](#examples-4)
  - [`src/error.rs`](#srcerrorrs)
    - [`JsonPathRouterError`](#jsonpathroutererror)
      - [example(s)](#examples-5)

## Directives in code cells (`dyn-rt-md-directive`)

A **directive** is a fenced code block in a code cell's markdown whose info
string is `<format> <absolute-URI>` (spaced) or `<format>?<absolute-URI>`
(url-like) — the URI (RFC 3986, parsed by `dyn-rt-uri`) is the request line,
the format token is the body's content type (required), the fenced literal is
the optional body. The generic machinery (extraction, `Directives` +
`DirectiveQuery`, serde payloads) lives in
[`dyn-rt-md-directive`](../md-directive). This kernel answers to directives
under the authority `jsonpath-router-kernel` — `/lookup` — and the
md-uri-router-kernel routes them here by matching
`dynrt://jsonpath-router-kernel/**`.

The same cell as markdown, as it would be written in a notebook code cell:

````markdown
```toml dynrt://jsonpath-router-kernel/lookup
key = "$.refs.add"
```
````

```rust
use dyn_rt_jsonpath_router_kernel::application::kernel::{find_lookup_directive, is_lookup};
use dyn_rt_md_directive::application::extract;

const F: &str = "\u{60}\u{60}\u{60}"; // three backticks, escaped so this doc's fences stay intact
let cell = format!("{F}toml dynrt://jsonpath-router-kernel/lookup\nkey = \"$.refs.add\"\n{F}\n");

let set = extract(&cell).unwrap();
let d = find_lookup_directive(&set).unwrap();
assert_eq!(d.uri.to_uri_string(), "dynrt://jsonpath-router-kernel/lookup");
assert!(is_lookup(d));
```

## All directives this kernel understands (full reference)

Exactly one op. The op is the URI **path**; the query/fragment are data, not
identity. Payloads are tables in the fence's format token — toml primary,
json/yaml behind the `json`/`yaml` features.

### `/lookup` — resolve a JSONPath key to a directive

Body (required): a table with `key` (string, required) — a JSONPath matched
against the shared `LookupRegistry` via lineage/score matching. The matched
entry's `ResolvedDirective` is injected into the cell as a new un-stamped
fence right after the lookup fence, the cell is re-rendered, and the original
message (new code) is routed back to the `dynrt` spec. The downstream reply
is returned unchanged — this kernel adds no outputs of its own.

````markdown
```toml dynrt://jsonpath-router-kernel/lookup
key = "$.refs.add"
```
````

### Error expectations

- a cell with NO `dynrt://jsonpath-router-kernel/*` directive → `LookupParse`
  ("no …/lookup directive in cell")
- a directive under the authority but not `/lookup` (e.g.
  `dynrt://jsonpath-router-kernel/other`) → `LookupParse` ("unknown op path")
- a body without a string `key` → `LookupParse` ("lacks a string key")
- a `key` no registered pattern matches → `UnknownReference { key }`
- no router wired → `NoRouter`; a downstream route failure → `Adapter`
- all of these produce an in-band `error` iopub broadcast (unless `silent`) +
  an `execute_reply` with `status: "error"`; nothing is routed on error

```rust
use std::sync::Arc;

use dyn_rt_jupyter_client::adapters::client::inprocess::InProcessTransport;
use dyn_rt_jupyter_client::application::client::JupyterClient;
use dyn_rt_jupyter_protocol::domain::msg;
use dyn_rt_jupyter_server::domain::server::{Content, ContentModel};
use dyn_rt_jsonpath_router_kernel::adapters::kernel::{
    JsonPathRouterProvisioner, register_on, wire_router,
};
use dyn_rt_jsonpath_router_kernel::application::kernel::LookupRegistry;
use dyn_rt_jsonpath_router_kernel::domain::kernel::ResolvedDirective;
use dyn_rt_md_uri_router_kernel::adapters::kernel::{
    MdUriRouterKernelProvisioner, compose_in_process_server,
};
use dyn_rt_reflect::{EntityMap, Reflect, box_reflect};
use dyn_rt_rust_fn_kernel::adapters::kernel::register_on as register_fn_on;
use dyn_rt_rust_fn_kernel::application::kernel::{FnContext, FnRegistry};

// the pointer table: '$.refs.add' -> the rust-fn invoke directive for add(20, 22)
let lookups = LookupRegistry::new();
lookups
    .register(
        "add-ref",
        "$.refs.add",
        ResolvedDirective::new(
            "toml",
            "dynrt://rust-fn-kernel/invoke",
            "fn_name = \"add\"\n\n[arguments.a]\ntype = \"value\"\nvalue = 20\n\n[arguments.b]\ntype = \"value\"\nvalue = 22\n",
        ),
    )
    .unwrap();

let fn_registry = FnRegistry::new();
fn_registry.register("add", |args: &EntityMap, _ctx: &FnContext| {
    let a = args.get("a").and_then(|v| v.reflect_scalar_i64()).unwrap_or(0);
    let b = args.get("b").and_then(|v| v.reflect_scalar_i64()).unwrap_or(0);
    Ok(box_reflect(a + b))
});

// plug both specs into the router provisioner and compose the server
let router_provisioner = MdUriRouterKernelProvisioner::new();
let jp_provisioner = JsonPathRouterProvisioner::new(lookups);
register_on(&router_provisioner, &jp_provisioner);
register_fn_on(&router_provisioner, Arc::new(fn_registry), FnContext::new());
let server = compose_in_process_server(router_provisioner);
wire_router(&server, &jp_provisioner);

let client = JupyterClient::new(InProcessTransport::new(server), "client-session", "tester");
client
    .save_contents(
        "demo.ipynb",
        ContentModel {
            path: String::new(),
            content: Content::Notebook(dyn_rt_jupyter_server::empty_notebook()),
            created: String::new(),
            last_modified: String::new(),
        },
    )
    .unwrap();
let session = client.open_session("demo.ipynb", None).unwrap();
assert_eq!(session.kernel.name, "dynrt");

// the lookup cell: dynrt router -> jsonpath-router (injects the resolved
// invoke) -> dynrt router -> rust-fn leaf executes -> 42
const F: &str = "\u{60}\u{60}\u{60}"; // three backticks, escaped so this doc's fences stay intact
let code = format!("{F}toml dynrt://jsonpath-router-kernel/lookup\nkey = \"$.refs.add\"\n{F}\n");
let outcome = client
    .execute(&session.kernel.id, &code, "cell-1", &session.id)
    .unwrap();
assert_eq!(outcome.reply.envelope.header.msg_type, msg::EXECUTE_REPLY);
let results: Vec<String> = outcome
    .outputs
    .iter()
    .filter(|m| m.envelope.header.msg_type == msg::EXECUTE_RESULT)
    .filter_map(|m| {
        m.envelope
            .content
            .reflect_as_any()
            .downcast_ref::<EntityMap>()
            .and_then(|c| c.get("data"))
            .and_then(dyn_rt_reflect::as_map)
            .and_then(|d| d.reflect_get(&box_reflect("text/plain".to_string())))
            .and_then(|t| t.reflect_scalar_string())
    })
    .collect();
assert_eq!(results, vec!["42"]);
```

## `src/domain/kernel.rs`

The op URIs the kernel answers to and the resolved-directive model.

### `KERNEL_AUTHORITY`, `LOOKUP_URI`

- represent: the authority all op URIs live under (`jsonpath-router-kernel`) and the lookup op (`dynrt://jsonpath-router-kernel/lookup`)

### `ResolvedDirective`

- represents: the directive a registered JSONPath pattern points at — `format` (code-block token), `uri` (absolute-URI tag), `body` (fenced literal, may be empty); `new(format, uri, body)` and `info()` = the fence info string `<format> <uri>`

#### example(s)

```rust
use dyn_rt_jsonpath_router_kernel::domain::kernel::{KERNEL_AUTHORITY, LOOKUP_URI, ResolvedDirective};

assert_eq!(KERNEL_AUTHORITY, "jsonpath-router-kernel");
assert_eq!(LOOKUP_URI, "dynrt://jsonpath-router-kernel/lookup");

let d = ResolvedDirective::new("toml", "dynrt://rust-fn-kernel/invoke", "fn_name = \"add\"\n");
assert_eq!(d.info(), "toml dynrt://rust-fn-kernel/invoke");
```

## `src/application/kernel/registry.rs`

The shared lookup registry: a `JsonPathRegistry<ResolvedDirective>` behind
`Arc<Mutex<..>>`.

### `LookupRegistry`

- methods: `new`, `register(name, pattern, resolved)` (`FailIfExists`), `remove(name) -> bool`, `names()` (insertion order), `len`, `is_empty`, `resolve(key) -> Result<Option<ResolvedDirective>, _>` (lineage/score matching, best pattern first; `Ok(None)` on no match)
- `Clone` shares the same store — the provisioner hands clones to every launched kernel

#### example(s)

```rust
use dyn_rt_jsonpath_router_kernel::application::kernel::LookupRegistry;
use dyn_rt_jsonpath_router_kernel::domain::kernel::ResolvedDirective;

let registry = LookupRegistry::new();
registry
    .register(
        "add-ref",
        "$.refs.add",
        ResolvedDirective::new("toml", "dynrt://rust-fn-kernel/invoke", "fn_name = \"add\"\n"),
    )
    .unwrap();
registry
    .register("wild", "$.refs.*", ResolvedDirective::new("toml", "dynrt://rust-fn-kernel/invoke", "fn_name = \"double\"\n"))
    .unwrap();

assert_eq!(registry.names(), vec!["add-ref".to_string(), "wild".to_string()]);
assert_eq!(registry.resolve("$.refs.add").unwrap().unwrap().body, "fn_name = \"add\"\n");
assert_eq!(registry.resolve("$.refs.double").unwrap().unwrap().body, "fn_name = \"double\"\n");
assert!(registry.resolve("$.other.x").unwrap().is_none());

// clones share the store
let shared = registry.clone();
assert_eq!(shared.len(), 2);
assert!(registry.remove("wild"));
assert!(registry.resolve("$.refs.double").unwrap().is_none());
```

## `src/application/kernel/lookup.rs`

Lookup directive discovery, payload parsing, resolution, and AST injection.

### `find_lookup_directive`, `is_lookup`

- represent: the first directive addressed to authority `jsonpath-router-kernel`, and whether a directive is the `/lookup` op

### `parse_lookup_key`, `resolve_lookup`

- represent: parsing the lookup body (its declared format, via reflect's deser helpers) to the string `key`; resolving a directive against the registry to a `ResolvedDirective` (`UnknownReference` on no match)

### `inject_directive`

- represents: inserting the resolved directive into the parsed AST as a new fenced block right after the lookup fence (un-stamped, so the router routes it on the next hop)

#### example(s)

```rust
use dyn_rt_comrak_markdown::adapters::comrak::ComrakParser;
use dyn_rt_comrak_markdown::application::{parse, render};
use dyn_rt_comrak_markdown::domain::{Arena, AstNode};
use dyn_rt_jsonpath_router_kernel::application::kernel::{
    LookupRegistry, find_lookup_directive, inject_directive, parse_lookup_key, resolve_lookup,
};
use dyn_rt_jsonpath_router_kernel::domain::kernel::ResolvedDirective;
use dyn_rt_md_directive::application::extract;

const F: &str = "\u{60}\u{60}\u{60}"; // three backticks, escaped so this doc's fences stay intact
let code = format!("{F}toml dynrt://jsonpath-router-kernel/lookup\nkey = \"$.refs.add\"\n{F}\n");

let set = extract(&code).unwrap();
let lookup = find_lookup_directive(&set).unwrap().clone();
assert_eq!(parse_lookup_key(&lookup).unwrap(), "$.refs.add");

let registry = LookupRegistry::new();
registry
    .register(
        "add-ref",
        "$.refs.add",
        ResolvedDirective::new("toml", "dynrt://rust-fn-kernel/invoke", "fn_name = \"add\"\n"),
    )
    .unwrap();
let resolved = resolve_lookup(&lookup, &registry).unwrap();
assert_eq!(resolved.uri, "dynrt://rust-fn-kernel/invoke");

// inject + re-render: the cell now carries both directives
let parser = ComrakParser::new();
let arena: Arena<AstNode> = Arena::new();
let root = parse(&parser, &arena, &code).unwrap();
inject_directive(&arena, root, &lookup, &resolved).unwrap();
let rendered = render(&parser, &arena, root).unwrap();
let again = extract(&rendered).unwrap();
let uris: Vec<String> = again.as_slice().iter().map(|d| d.uri.to_uri_string()).collect();
assert_eq!(
    uris,
    vec![
        "dynrt://jsonpath-router-kernel/lookup".to_string(),
        "dynrt://rust-fn-kernel/invoke".to_string()
    ]
);
```

## `src/application/kernel/jsonpath_router_kernel.rs`

The middleware kernel itself: a `KernelBackend` over the shared registry + a
`KernelRouter` slot.

### `JsonPathRouterKernel`

- represents: `new(registry, Option<router>)` / `with_shared_router(registry, shared_slot)` (the provisioner shares one slot across launched kernels); `registry()`, `set_router(router)`, `execution_count()`, `interrupted()`, `shutdowns()`
- `handle` behavior: `execute_request` extracts the cell's directives, finds the lookup directive, resolves its key, injects the resolved directive, re-renders, and routes the original message (new code) back to the `dynrt` spec — returning the downstream reply unchanged; resolution/routing failures become an in-band `error` broadcast (unless `silent`) + an `execute_reply` with `status: "error"`; `shutdown_request` / `interrupt_request` answered per protocol; anything else is `InvalidRequest`

#### example(s)

```rust
use std::sync::Arc;

use dyn_rt_jupyter_protocol::application::{execute_request, reply_envelope};
use dyn_rt_jupyter_protocol::domain::{Channel, Message, msg};
use dyn_rt_jupyter_server::domain::server::{ExecutionContext, KernelBackend, KernelReply};
use dyn_rt_jupyter_server::error::ServerError;
use dyn_rt_jsonpath_router_kernel::application::kernel::{JsonPathRouterKernel, LookupRegistry};
use dyn_rt_jsonpath_router_kernel::domain::kernel::ResolvedDirective;
use dyn_rt_md_uri_router_kernel::domain::kernel::KernelRouter;
use dyn_rt_reflect::{EntityMap, box_reflect, entity_map};

// a stub router that asserts what it was asked to route, then answers ok
struct StubRouter;
impl KernelRouter for StubRouter {
    fn route(
        &self,
        kernel_name: &str,
        message: Message,
        _ctx: &ExecutionContext,
    ) -> Result<KernelReply, ServerError> {
        assert_eq!(kernel_name, "dynrt");
        let content = message
            .envelope
            .content
            .reflect_as_any()
            .downcast_ref::<EntityMap>()
            .unwrap();
        let code = content.get_str("code").unwrap().to_string();
        // the routed-back cell now contains the resolved directive
        assert!(code.contains("dynrt://rust-fn-kernel/invoke"));
        Ok(KernelReply {
            reply: Some(Message {
                envelope: reply_envelope(
                    &message.envelope,
                    msg::EXECUTE_REPLY,
                    box_reflect(entity_map! {
                        "status" => "ok".to_string(),
                        "execution_count" => 1i64,
                        "user_expressions" => EntityMap::new(),
                    }),
                ),
                channel: Channel::Shell,
            }),
            broadcasts: Vec::new(),
        })
    }
}

let registry = LookupRegistry::new();
registry
    .register(
        "add-ref",
        "$.refs.add",
        ResolvedDirective::new("toml", "dynrt://rust-fn-kernel/invoke", "fn_name = \"add\"\n"),
    )
    .unwrap();
let mut kernel = JsonPathRouterKernel::new(registry, Some(Arc::new(StubRouter)));

const F: &str = "\u{60}\u{60}\u{60}"; // three backticks, escaped so this doc's fences stay intact
let code = format!("{F}toml dynrt://jsonpath-router-kernel/lookup\nkey = \"$.refs.add\"\n{F}\n");
let reply = kernel
    .handle(&execute_request(&code, "c1", "s1", "tester"), &ExecutionContext::default())
    .unwrap();
assert_eq!(
    reply.reply.unwrap().envelope.header.msg_type,
    msg::EXECUTE_REPLY
);
assert_eq!(kernel.execution_count(), 1);
```

## `src/adapters/kernel.rs`

The jupyter-server adapter: a `KernelProvisioner` launching
`JsonPathRouterKernel` middlewares under the `jsonpath-router` kernelspec,
all sharing one registry + one router slot.

### `JSONPATH_ROUTER_SPEC_NAME`, `JSONPATH_ROUTER_URI_PATTERN`

- represent: the kernelspec name (`"jsonpath-router"`) and the URI pattern all op directives live under (`dynrt://jsonpath-router-kernel/**` — declared in the spec's `uri_patterns` metadata, which seeds the router's `UriKernelRegistry`)

### `JsonPathRouterProvisioner`

- represents: `new(registry: LookupRegistry)`; `registry()`, `set_router(router)`, `spec() -> KernelSpec`; `launch` rejects any other name with `UnknownKernel`

### `register_on`, `wire_router`

- represent: `register_on(&MdUriRouterKernelProvisioner, &JsonPathRouterProvisioner)` registers the spec so the `dynrt` router routes lookup directives here (and sessions can bind `jsonpath-router` directly); `wire_router(&InProcessServer, &JsonPathRouterProvisioner)` wires the server-side router into the shared slot after `compose_in_process_server`

#### example(s)

See the end-to-end example in [All directives this kernel understands (full
reference)](#all-directives-this-kernel-understands-full-reference) — it wires
`register_on` + `wire_router` + `compose_in_process_server` and executes a
lookup cell through the full chain (`dynrt` -> `jsonpath-router` -> `dynrt` ->
`rust-fn`) expecting `42`.

## `src/error.rs`

One closed error enum for the module (ADR 0002).

### `JsonPathRouterError`

- `Markdown { message }` — the code-cell markdown failed to parse/render (`From<MdDirectiveError>`)
- `LookupParse { message }` — payload parse failure, missing string `key`, no lookup directive in the cell, or an unknown op path under the authority
- `UnknownReference { key }` — no registered JSONPath pattern matches the lookup `key`
- `NoRouter` — the kernel was launched without a router wired (call `wire_router`)
- `Adapter(Box<dyn std::error::Error>)` — an underlying adapter failed (e.g. the downstream route); chained via `Error::source()`; `From<PathRegistryError>` maps into `LookupParse`

#### example(s)

```rust
use dyn_rt_jsonpath_router_kernel::error::JsonPathRouterError;

let err = JsonPathRouterError::UnknownReference {
    key: "$.refs.nope".to_string(),
};
assert_eq!(err.to_string(), "no reference matches key '$.refs.nope'");

let err = JsonPathRouterError::NoRouter;
assert_eq!(
    err.to_string(),
    "jsonpath-router-kernel has no router wired (call wire_router)"
);
```
