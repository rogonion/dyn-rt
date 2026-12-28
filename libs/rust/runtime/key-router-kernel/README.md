# dyn-rt-key-router-kernel

A jupyter-server **middleware kernel** behind `dyn-rt-md-uri-router-kernel`
that resolves a `dynrt://key-router-kernel/lookup` directive's `key` — ANY
hashable value, not just strings — against a shared `KeyRegistry`, injects the
resolved directive into the cell as a new un-stamped fence, and sends the whole
cell back to the `dynrt` router for the next hop. It never executes cells
itself — the stamp chain is the loop guard.

> Generalizes the earlier jsonpath-only router (ADR 0023): the key is the
> address, whatever its kind. Replaces the old-generation reference-router
> design — no ReferenceProvider port, no `reference_db_type` dispatch.

Features:

- one op: `dynrt://key-router-kernel/lookup` with body `key = <any wire scalar>` (bool / i64 / string; floats and composites are rejected — they are not `Eq`+`Hash`) plus optional `type = "<processor>"` (default `"hashmap"`)
- a composite domain port `KeyRouterKernel` (ADR 0024) defining what it means to BE a key-router-kernel, with the whole resolve flow as its default `resolve_cell` method
- a standalone, `Arc`-shareable **`LookupRegistry` port** = one central `HashMap<LookupKey, ResolvedDirective>` + pluggable **lookup processors** (`register` / `remove` / `names` / `lookup` / `register_processor`); the default adapter is `DefaultLookupRegistry`
- keys follow the value's own native `Hash`/`Eq` via the object-safe `ReflectKey` trait (`42i64 != "42"`); registration **canonicalizes** through the named processor first, so duplicate detection sees canonical keys (`$['a']` ≡ `$.a` under jsonpath)
- built-in processors (`adapters/processors.rs`): `"hashmap"` (default exact full-comparison lookup), `"jsonpath"` (canonical path patterns, hook-fed `JsonPathRegistry` index, lineage/score matching: exact < wildcard < descent < root), and `"type"` (typeid keys via `type_key_of` — scalar type name, `map`/`sequence` for containers; exact string match); processors get `on_registered`/`on_removed` hooks to maintain their indexes, so one registry holds many key kinds side by side
- typed directive builders (`src/adapters/directives.rs`): `LookupPayload` constructs/deconstructs lookup directives in toml/json/yaml without string concatenation; shared `.ipynb` fixtures in `libs/testdata/key-router-kernel/`
- `KeyRouterProvisioner` (kernelspec `key-router`) + `register_on` to plug the spec into a `MdUriRouterKernelProvisioner` (its `uri_patterns` metadata seeds the router registry) + `wire_router` to wire the server-side router after composing

Use cases:

- a searchable "pointer table": keys of any kind -> the directive (cell snippet) that handles them, managed in-program and shared across kernel instances
- indirection in notebooks: a cell references a key instead of inlining the full target directive — the schema/validation layer registers converters/validators per path or per type this way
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
  pattern); this crate is another (reference resolution by key).
- **endpoint (leaf) kernels** execute the cell and produce the outputs:
  `execute_result` / `error` iopub broadcasts + the `execute_reply`. They never
  route — see `dyn-rt-fn-kernel`.

## What it means to be a key-router-kernel

A key-router-kernel is not one object — it is **two role ports + the kernel
engine + a back-channel**, bundled by **one composite port** (ADR 0024):

```
KeyRouterKernel  (composite port: what it means to BE a key-router-kernel)
├── LookupRegistry   key -> ResolvedDirective pointer table + processors
├── KernelRouter    the back-channel to the dynrt router (shared slot)
└── KernelBackend   the kernel engine (info / handle / interrupt / shutdown)
```

Each part, what it does, and where its full example lives:

### 1. `LookupRegistry` — the pointer-table role port

- does: `register(processor_type, name, key, directive, mode)` (canonicalizes
  through the named processor first), `register_new`, `register_processor`,
  `remove`, `names`, `len`, `processor_types`, `has_processor`,
  `lookup(processor_type, query) -> Option<ResolvedDirective>` — all `&self`
  (interior mutability), so the `Arc`-shared handle is manageable in-program
  even after launch.
- default: [`DefaultLookupRegistry`](#defaultlookupregistry) in
  `src/adapters/registry.rs` (with the `KeyRegistry` core).

### 2. `KernelRouter` — the back-channel to `dynrt`

- the shared `Arc<Mutex<Option<Arc<dyn KernelRouter>>>>` slot, wired once by
  the provisioner's `wire_router`; resolved cells are routed back to the
  `dynrt` spec through it.

### 3. `KernelBackend` — the kernel engine (shared with every kernel crate)

- methods: `info()`, `handle(request, ctx) -> KernelReply`, `interrupt()`,
  `shutdown(restart)`. The composite port's default `resolve_cell` drives one
  `execute_request`.

### 4. `KeyRouterKernel` — the composite port that bundles 1–3

- `trait KeyRouterKernel: KernelBackend` with accessors `registry()` /
  `router_slot()` / `parser()`, and the default method `resolve_cell(request,
ctx)` — the whole flow: find the lookup directive, resolve its key via the
  registry + named processor, inject the resolved directive as a new
  un-stamped fence, re-render the cell, route the whole message back to `dynrt`;
  failures become an in-band `error` broadcast + `status: "error"` reply.
- default adapter: [`DefaultKeyRouterKernel`](#defaultkeyroutekernel) in
  `src/adapters/kernel/default.rs`.

## Contents

- [dyn-rt-key-router-kernel](#dyn-rt-key-router-kernel)
  - [Kernel classification: middleware vs endpoint](#kernel-classification-middleware-vs-endpoint)
  - [What it means to be a key-router-kernel](#what-it-means-to-be-a-key-router-kernel)
  - [Contents](#contents)
  - [Directives in code cells (`dyn-rt-md-directive`)](#directives-in-code-cells-dyn-rt-md-directive)
  - [All directives this kernel understands (full reference)](#all-directives-this-kernel-understands-full-reference)
    - [`/lookup` — resolve a key to a directive](#lookup--resolve-a-key-to-a-directive)
    - [Error expectations](#error-expectations)
  - [`src/domain/kernel.rs`](#srcdomainkernelrs)
    - [`KERNEL_AUTHORITY`, `LOOKUP_URI`, `HASHMAP_PROCESSOR`, `JSONPATH_PROCESSOR`](#kernel_authority-lookup_uri-hashmap_processor-jsonpath_processor)
    - [`ReflectKey`, `LookupKey`](#reflectkey-lookupkey)
    - [`ResolvedDirective`](#resolveddirective)
    - [`KeyRouterKernel` (composite port, ADR 0024)](#keyrouterkernel-composite-port-adr-0024)
      - [example(s)](#examples)
  - [`src/domain/processor.rs`](#srcdomainprocessorrs)
    - [`LookupRegistry` (port)](#lookupregistry-port)
    - [`LookupProcessor`, `RegisterMode`, `RegistryEntries`](#lookupprocessor-registermode-registryentries)
  - [`src/domain/lookup.rs`](#srcdomainlookuprs)
    - [`LookupRequest`, `find_lookup_directive`, `is_lookup`](#lookuprequest-find_lookup_directive-is_lookup)
    - [`parse_lookup`, `resolve_lookup`](#parse_lookup-resolve_lookup)
    - [`inject_directive`](#inject_directive)
      - [example(s)](#examples-1)
  - [`src/adapters/registry.rs`](#srcadaptersregistryrs)
    - [`KeyRegistry`, `DefaultLookupRegistry`](#keyregistry-defaultlookupregistry)
      - [example(s)](#examples-2)
  - [`src/adapters/processors.rs`](#srcadaptersprocessorsrs)
    - [`HashmapLookupProcessor`, `JsonpathLookupProcessor`](#hashmaplookupprocessor-jsonpathlookupprocessor)
  - [`src/adapters/directives.rs`](#srcadaptersdirectivesrs)
    - [`LookupPayload`, `lookup_uri`, `lookup_of`](#lookuppayload-lookup_uri-lookup_of)
      - [example(s)](#examples-3)
  - [`src/adapters/kernel/default.rs`](#srcadapterskerneldefaultrs)
    - [`DefaultKeyRouterKernel`](#defaultkeyroutekernel)
      - [example(s)](#examples-4)
  - [`src/adapters/kernel/mod.rs`](#srcadapterskernelmodrs)
    - [`KEY_ROUTER_SPEC_NAME`, `KEY_ROUTER_URI_PATTERN`](#key_router_spec_name-key_router_uri_pattern)
    - [`KeyRouterProvisioner`](#keyrouterprovisioner)
    - [`register_on`, `wire_router`](#register_on-wire_router)
      - [example(s)](#examples-5)
  - [`src/error.rs`](#srcerrorrs)
    - [`KeyRouterError`](#keyroutererror)
      - [example(s)](#examples-6)
  - [Setting up a key-router kernel, step by step](#setting-up-a-key-router-kernel-step-by-step)

## Directives in code cells (`dyn-rt-md-directive`)

A **directive** is a fenced code block in a code cell's markdown whose info
string is `<format> <absolute-URI>` (spaced) or `<format>?<absolute-URI>`
(url-like) — the URI (RFC 3986, parsed by `dyn-rt-uri`) is the request line,
the format token is the body's content type (required), the fenced literal is
the optional body. The generic machinery (extraction, `Directives` +
`DirectiveQuery`, serde payloads) lives in
[`dyn-rt-md-directive`](../md-directive). This kernel answers to directives
under the authority `key-router-kernel` — `/lookup` — and the
md-uri-router-kernel routes them here by matching
`dynrt://key-router-kernel/**`.

The same cell as markdown, as it would be written in a notebook code cell:

````markdown
```toml dynrt://key-router-kernel/lookup
type = "jsonpath"
key = "$.refs.add"
```
````

```rust
use dyn_rt_key_router_kernel::domain::lookup::{find_lookup_directive, is_lookup, parse_lookup};
use dyn_rt_md_directive::application::extract;

const F: &str = "\u{60}\u{60}\u{60}"; // three backticks, escaped so this doc's fences stay intact
let cell = format!("{F}toml dynrt://key-router-kernel/lookup\ntype = \"jsonpath\"\nkey = \"$.refs.add\"\n{F}\n");

let set = extract(&cell).unwrap();
let d = find_lookup_directive(&set).unwrap();
assert_eq!(d.uri.to_uri_string(), "dynrt://key-router-kernel/lookup");
assert!(is_lookup(d));
let req = parse_lookup(d).unwrap();
assert_eq!(req.processor_type, "jsonpath");
assert_eq!(req.key.stable_string(), "$.refs.add");
```

## All directives this kernel understands (full reference)

Exactly one op. The op is the URI **path**; the query/fragment are data, not
identity. Payloads are tables in the fence's format token — toml primary,
json/yaml behind the `json`/`yaml` features.

### `/lookup` — resolve a key to a directive

Body (required): a table with `key` (required — any wire scalar: bool, i64,
string) and optional `type` (string, the lookup processor; default
`"hashmap"`). The key is resolved against the shared `LookupRegistry` via the
named processor; the matched entry's `ResolvedDirective` is injected into the
cell as a new un-stamped fence right after the lookup fence, the cell is
re-rendered, and the original message (new code) is routed back to the `dynrt`
spec. The downstream reply is returned unchanged — this kernel adds no outputs
of its own.

````markdown
```toml dynrt://key-router-kernel/lookup
key = 42
```
````

### Error expectations

- a cell with NO `dynrt://key-router-kernel/*` directive → `LookupParse`
  ("no …/lookup directive in cell")
- a directive under the authority but not `/lookup` → `LookupParse` ("unknown
  op path")
- a body without `key`, or a non-scalar/float `key` → `LookupParse` /
  `Registry`
- an unregistered `type` → `UnknownProcessor`
- a `key` no entry matches under its processor → `UnknownReference`
- no router wired → `NoRouter`; a downstream route failure → `Adapter`
- all of these produce an in-band `error` iopub broadcast (unless `silent`) +
  an `execute_reply` with `status: "error"`; nothing is routed on error

```rust
use std::sync::Arc;

use dyn_rt_jupyter_client::adapters::client::local::LocalTransport;
use dyn_rt_jupyter_client::DefaultJupyterClient;
use dyn_rt_jupyter_protocol::domain::msg;
use dyn_rt_jupyter_server::domain::server::{Content, ContentModel};
use dyn_rt_key_router_kernel::adapters::kernel::{
    KeyRouterProvisioner, register_on, wire_router,
};
use dyn_rt_key_router_kernel::adapters::registry::DefaultLookupRegistry;
use dyn_rt_key_router_kernel::domain::kernel::{
    JSONPATH_PROCESSOR, LookupKey, ResolvedDirective,
};
use dyn_rt_key_router_kernel::domain::processor::LookupRegistry;
use dyn_rt_md_uri_router_kernel::adapters::kernel::{
    MdUriRouterKernelProvisioner, compose_local_server,
};
use dyn_rt_reflect::{EntityMap, Reflect, box_reflect};
use dyn_rt_fn_kernel::adapters::kernel::register_on as register_fn_on;
use dyn_rt_fn_kernel::adapters::registry::DefaultFnRegistry;
use dyn_rt_fn_kernel::domain::ctx::FnContext;
use dyn_rt_fn_kernel::domain::kernel::{FnRegistry, register_fn};

// the pointer table: '$.refs.add' -> the fn invoke directive for add(20, 22)
let lookups: Arc<dyn LookupRegistry> = Arc::new(DefaultLookupRegistry::new());
lookups
    .register_new(
        JSONPATH_PROCESSOR,
        "add-ref",
        LookupKey::new("$.refs.add".to_string()),
        ResolvedDirective::new(
            "toml",
            "dynrt://fn-kernel/invoke",
            "fn_name = \"add\"\n\n[arguments.a]\ntype = \"value\"\nvalue = 20\n\n[arguments.b]\ntype = \"value\"\nvalue = 22\n",
        ),
    )
    .unwrap();

let fn_registry = DefaultFnRegistry::new();
register_fn(&fn_registry, "add", |args: &EntityMap, _ctx: &FnContext| {
    let a = args.get("a").and_then(|v| v.reflect_scalar_i64()).unwrap_or(0);
    let b = args.get("b").and_then(|v| v.reflect_scalar_i64()).unwrap_or(0);
    Ok(box_reflect(a + b))
});

// plug both specs into the router provisioner and compose the server
let router_provisioner = MdUriRouterKernelProvisioner::new();
let kr_provisioner = KeyRouterProvisioner::new(lookups);
register_on(&router_provisioner, &kr_provisioner);
register_fn_on(&router_provisioner, Arc::new(fn_registry), FnContext::new());
let server = compose_local_server(router_provisioner);
wire_router(&server.kernels, &kr_provisioner);

let client = DefaultJupyterClient::new(LocalTransport::new(server), "client-session", "tester");
client
    .save_contents(
        "demo.ipynb",
        ContentModel {
            path: String::new(),
            content: Content::Notebook(dyn_rt_jupyter_server::empty_notebook()),
            created: String::new(),
            last_modified: String::new(),
        },
    ).await
    .unwrap();
let session = client.open_session("demo.ipynb", None).await.unwrap();
assert_eq!(session.kernel.name, "dynrt");

// the lookup cell: dynrt router -> key-router (injects the resolved invoke)
// -> dynrt router -> fn leaf executes -> 42
const F: &str = "\u{60}\u{60}\u{60}"; // three backticks, escaped so this doc's fences stay intact
let code = format!("{F}toml dynrt://key-router-kernel/lookup\ntype = \"jsonpath\"\nkey = \"$.refs.add\"\n{F}\n");
let outcome = client
    .execute(&session.kernel.id, &code, "cell-1", &session.id).await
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

The op URIs, the processor type consts, the hashable key, the
resolved-directive model, and the composite `KeyRouterKernel` port (ADR 0024).

### `KERNEL_AUTHORITY`, `LOOKUP_URI`, `HASHMAP_PROCESSOR`, `JSONPATH_PROCESSOR`

- represent: the authority (`key-router-kernel`), the lookup op
  (`dynrt://key-router-kernel/lookup`), and the two built-in processor types
  (`"hashmap"` default, `"jsonpath"`)

### `ReflectKey`, `LookupKey`

- `ReflectKey`: object-safe key trait (`Reflect` + `key_hash`/`key_eq`/`key_clone` shims), blanket-implemented for every `T: Reflect + Hash + Eq`
- `LookupKey(Box<dyn ReflectKey>)`: `Hash`/`Eq` delegate to the value's own native impls; `new(value: impl ReflectKey)`, `from_reflect(Box<dyn Reflect>)` (normalizes wire scalars bool/i64/string; rejects floats and composites), `stable_string()` for display

### `ResolvedDirective`

- represents: the directive a registered key points at — `format` (code-block token), `uri` (absolute-URI tag), `body`; `new(format, uri, body)` and `info()` = the fence info string `<format> <uri>`; `to_directive()` / `to_fence()` build the fence this entry injects into the cell (pure-URI when the body is empty)

### `KeyRouterKernel` (composite port, ADR 0024)

- `trait KeyRouterKernel: KernelBackend` — what it means to BE a key-router-kernel (a middleware: resolve + inject + re-route, never execute). Accessors: `registry() -> &Arc<dyn LookupRegistry>`, `router_slot() -> &Arc<Mutex<Option<Arc<dyn KernelRouter>>>>`, `parser() -> &dyn MarkdownParser`
- default method `resolve_cell(request, ctx)` — the whole resolve flow (find lookup directive → resolve via registry + named processor → inject as an un-stamped fence → re-render → route back to `dynrt`; failures = in-band `error` broadcast + `status: "error"` reply)
- default impl: [`DefaultKeyRouterKernel`](#defaultkeyroutekernel) in `src/adapters/kernel/default.rs`

#### example(s)

```rust
use dyn_rt_key_router_kernel::domain::kernel::{
    HASHMAP_PROCESSOR, JSONPATH_PROCESSOR, KERNEL_AUTHORITY, LOOKUP_URI, LookupKey,
    ResolvedDirective,
};

assert_eq!(KERNEL_AUTHORITY, "key-router-kernel");
assert_eq!(LOOKUP_URI, "dynrt://key-router-kernel/lookup");
assert_eq!(HASHMAP_PROCESSOR, "hashmap");
assert_eq!(JSONPATH_PROCESSOR, "jsonpath");

let d = ResolvedDirective::new("toml", "dynrt://fn-kernel/invoke", "fn_name = \"add\"\n");
assert_eq!(d.info(), "toml dynrt://fn-kernel/invoke");

// keys follow the value's own Hash/Eq: 42i64 != "42"
assert_ne!(LookupKey::new(42i64), LookupKey::new("42".to_string()));
assert_eq!(LookupKey::new(42i64), LookupKey::new(42i64));
assert_eq!(LookupKey::new(true), LookupKey::new(true));
```

## `src/domain/processor.rs`

The two registry ports (`LookupRegistry`, `LookupProcessor`) and the register mode.

### `LookupRegistry` (port)

- represents: the shared pointer table — one central `HashMap<LookupKey, (name, ResolvedDirective)>` + the registered processors. All `&self` (interior mutability), so an `Arc<dyn LookupRegistry>` handle is shareable across kernel instances and manageable in-program after launch
- methods: `register(processor_type, name, key, directive, mode)`, `register_new` (default `FailIfExists`), `register_processor(Box<dyn LookupProcessor>)`, `remove`, `names`, `len`/`is_empty`, `processor_types`, `has_processor`, `lookup(processor_type, query) -> Result<Option<ResolvedDirective>, _>`
- default impl: [`DefaultLookupRegistry`](#keyregistry-defaultlookupregistry) in `src/adapters/registry.rs`

### `LookupProcessor`, `RegisterMode`, `RegistryEntries`

- `LookupProcessor`: `processor_type()`, `canonicalize(key)` (strict gate before central registration), `on_registered(name, key)` / `on_removed(name, key)` (lenient hooks — every processor hears every change to maintain its index; skip foreign keys), `lookup(query, entries) -> Vec<LookupKey>` best-first
- `RegisterMode`: `FailIfExists` (default; errors on duplicate canonical key or name) / `Override` (replace in place)
- `RegistryEntries`: the central map type `HashMap<LookupKey, (String, ResolvedDirective)>`

## `src/adapters/registry.rs`

The DEFAULT [`LookupRegistry`](#lookupregistry-port) implementation: `KeyRegistry` (the `&mut` core — central map + processors) and `DefaultLookupRegistry` (the `Clone` handle implementing the port, all `&self` via interior mutability).

### `KeyRegistry`, `DefaultLookupRegistry`

- `KeyRegistry::new()` ships the `hashmap` + `jsonpath` + `type` processors; `add_processor` registers more
- port methods (on `DefaultLookupRegistry`): `register(processor_type, name, key, directive, mode)`, `register_new` (FailIfExists), `register_processor`, `remove(name)`, `names()` (insertion order), `len`, `is_empty`, `processor_types`, `has_processor`, `lookup(processor_type, query) -> Result<Option<ResolvedDirective>, _>`

#### example(s)

```rust
use std::sync::Arc;

use dyn_rt_key_router_kernel::adapters::registry::DefaultLookupRegistry;
use dyn_rt_key_router_kernel::domain::kernel::{
    HASHMAP_PROCESSOR, JSONPATH_PROCESSOR, LookupKey, ResolvedDirective,
};
use dyn_rt_key_router_kernel::domain::processor::LookupRegistry;

let registry: Arc<dyn LookupRegistry> = Arc::new(DefaultLookupRegistry::new());
assert_eq!(registry.processor_types(), vec!["hashmap".to_string(), "jsonpath".to_string()]);

// a jsonpath entry and a plain hashmap entry side by side in ONE registry
registry
    .register_new(
        JSONPATH_PROCESSOR,
        "add-ref",
        LookupKey::new("$.refs.add".to_string()),
        ResolvedDirective::new("toml", "dynrt://fn-kernel/invoke", "fn_name = \"add\"\n"),
    )
    .unwrap();
registry
    .register_new(
        HASHMAP_PROCESSOR,
        "answer",
        LookupKey::new(42i64),
        ResolvedDirective::new("toml", "dynrt://fn-kernel/invoke", "fn_name = \"add\"\n"),
    )
    .unwrap();

assert_eq!(
    registry
        .lookup(JSONPATH_PROCESSOR, &LookupKey::new("$.refs.add".to_string()))
        .unwrap()
        .unwrap()
        .uri,
    "dynrt://fn-kernel/invoke"
);
assert!(registry
    .lookup(HASHMAP_PROCESSOR, &LookupKey::new(42i64))
    .unwrap()
    .is_some());
assert!(registry
    .lookup(HASHMAP_PROCESSOR, &LookupKey::new("42".to_string()))
    .unwrap()
    .is_none()); // i64 42 != String "42"
assert!(registry
    .lookup(JSONPATH_PROCESSOR, &LookupKey::new("$.refs.nope".to_string()))
    .unwrap()
    .is_none());

// canonicalization: "$['refs']['add']" collides with '$.refs.add'
assert!(registry
    .register_new(
        JSONPATH_PROCESSOR,
        "dup",
        LookupKey::new("$['refs']['add']".to_string()),
        ResolvedDirective::new("toml", "dynrt://x/dup", ""),
    )
    .is_err());
```

## `src/adapters/processors.rs`

The DEFAULT built-in lookup processors (registered by `DefaultLookupRegistry::new`).

### `HashmapLookupProcessor`, `JsonpathLookupProcessor`

- `HashmapLookupProcessor` (`"hashmap"`, default): identity canonicalize; `lookup` = exact `entries.get(query).await` full-comparison hit
- `JsonpathLookupProcessor` (`"jsonpath"`): `canonicalize` parses the string key and returns the `PathPattern` canonical form (rejects non-strings and invalid paths); hooks feed/remove a `JsonPathRegistry<LookupKey>` index (skipping foreign keys); `lookup` parses the query and returns matches in lineage/score order (exact < wildcard < descent < root-level)

## `src/domain/lookup.rs`

The `dynrt://key-router-kernel/lookup` directive grammar: discovery, payload parsing, resolution against the `LookupRegistry` port, and AST injection.

### `LookupRequest`, `find_lookup_directive`, `is_lookup`

- `LookupRequest { processor_type, key }`: a parsed lookup payload (default `"hashmap"`)
- `find_lookup_directive` / `is_lookup`: the first directive addressed to authority `key-router-kernel`, and whether it is the `/lookup` op

### `parse_lookup`, `resolve_lookup`

- `parse_lookup(directive)`: body (its declared format, via reflect's deser helpers) → `LookupRequest`; `key` required, `type` optional
- `resolve_lookup(directive, registry)`: → `ResolvedDirective` (`UnknownProcessor` / `UnknownReference`)

### `inject_directive`

- inserts the resolved directive into the parsed AST as a new fenced block right after the lookup fence (un-stamped, so the router routes it on the next hop)

#### example(s)

```rust
use std::sync::Arc;

use dyn_rt_comrak_markdown::adapters::comrak::ComrakParser;
use dyn_rt_comrak_markdown::application::{parse, render};
use dyn_rt_comrak_markdown::domain::{Arena, AstNode};
use dyn_rt_key_router_kernel::adapters::registry::DefaultLookupRegistry;
use dyn_rt_key_router_kernel::domain::kernel::{JSONPATH_PROCESSOR, LookupKey, ResolvedDirective};
use dyn_rt_key_router_kernel::domain::lookup::{find_lookup_directive, inject_directive, resolve_lookup};
use dyn_rt_key_router_kernel::domain::processor::LookupRegistry;
use dyn_rt_md_directive::application::extract;

const F: &str = "\u{60}\u{60}\u{60}"; // three backticks, escaped so this doc's fences stay intact
let code = format!("{F}toml dynrt://key-router-kernel/lookup\ntype = \"jsonpath\"\nkey = \"$.refs.add\"\n{F}\n");

let set = extract(&code).unwrap();
let lookup = find_lookup_directive(&set).unwrap().clone();

let registry: Arc<dyn LookupRegistry> = Arc::new(DefaultLookupRegistry::new());
registry
    .register_new(
        JSONPATH_PROCESSOR,
        "add-ref",
        LookupKey::new("$.refs.add".to_string()),
        ResolvedDirective::new("toml", "dynrt://fn-kernel/invoke", "fn_name = \"add\"\n"),
    )
    .unwrap();
let resolved = resolve_lookup(&lookup, registry.as_ref()).unwrap();
assert_eq!(resolved.uri, "dynrt://fn-kernel/invoke");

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
        "dynrt://key-router-kernel/lookup".to_string(),
        "dynrt://fn-kernel/invoke".to_string()
    ]
);
```

## `src/adapters/directives.rs`

Typed construction + deconstruction of lookup directives (feature-gated
`toml`/`yaml`/`json`; serde + serde_json imported ONLY here — ADR 0002/0003), on
top of `dyn-rt-md-directive`'s `directive_serde` adapter. Build lookup cells
from a typed struct — no string concatenation — and read them back typed.

### `LookupPayload`, `lookup_uri`, `lookup_of`

- `LookupPayload { processor_type: Option<String> (wire field `type`), key: PayloadValue }` — constructors `hashmap(&key)` (default processor, `type` omitted), `jsonpath("$.refs.add")`, `new(Some("kafka"), &key)`; `processor()` = the effective `type`
- build: `to_directive(format)` / `to_fence(format)`; read: `from_directive(&d)` / `from_cell(code)` / `lookup_of(&set)`; bridge to execution: `to_lookup_request()` → domain `LookupRequest` (+ `resolve_lookup`)
- `lookup_uri()` — the parsed `dynrt://key-router-kernel/lookup` URI; the inject side is typed via `ResolvedDirective::to_directive` / `to_fence`

#### example(s)

````rust
use dyn_rt_key_router_kernel::adapters::directives::LookupPayload;
use dyn_rt_key_router_kernel::domain::lookup::resolve_lookup;
use dyn_rt_key_router_kernel::domain::processor::LookupRegistry;
use dyn_rt_key_router_kernel::adapters::registry::DefaultLookupRegistry;
use dyn_rt_key_router_kernel::domain::kernel::{JSONPATH_PROCESSOR, LookupKey, ResolvedDirective};
use std::sync::Arc;

// build a lookup cell typed — no string concatenation
let payload = LookupPayload::jsonpath("$.refs.add");
let fence = payload.to_fence("toml").unwrap();
assert!(fence.contains("```toml dynrt://key-router-kernel/lookup"));
assert!(fence.contains("type = \"jsonpath\"") && fence.contains("key = \"$.refs.add\""));

// read it back typed (toml/json/yaml round-trip)
let directive = payload.to_directive("json").unwrap();
assert_eq!(LookupPayload::from_directive(&directive).unwrap(), payload);

// bridge into the domain resolve path
let request = payload.to_lookup_request().unwrap();
assert_eq!(request.processor_type, "jsonpath");
let registry: Arc<dyn LookupRegistry> = Arc::new(DefaultLookupRegistry::new());
registry
    .register_new(
        JSONPATH_PROCESSOR,
        "add-ref",
        LookupKey::new("$.refs.add".to_string()),
        ResolvedDirective::new("toml", "dynrt://fn-kernel/invoke", "fn_name = \"add\"\n"),
    )
    .unwrap();
let resolved = resolve_lookup(&payload.to_directive("toml").unwrap(), registry.as_ref()).unwrap();
assert_eq!(resolved.uri, "dynrt://fn-kernel/invoke");
// the inject side is typed too: the resolved entry builds its own fence
assert!(resolved.to_fence().unwrap().contains("```toml dynrt://fn-kernel/invoke"));
````

## `src/adapters/kernel/default.rs`

The DEFAULT [`KeyRouterKernel`](#keyrouterkernel-composite-port-adr-0024) adapter: the middleware kernel itself. The resolve flow is the composite port's default `resolve_cell`; this adapter adds the concrete parser, the shared router slot, the bookkeeping counters, and the `KernelBackend` glue.

### `DefaultKeyRouterKernel`

- represents: `new(registry: Arc<dyn LookupRegistry>, Option<router>)` / `with_shared_router(registry, shared_slot)`; `registry_handle()`, `set_router(router)`, `execution_count()`, `interrupted()`, `shutdowns()`
- `handle` behavior: `execute_request` runs the port's default `resolve_cell` — find the lookup directive, resolve its key via the named processor, inject the resolved directive, re-render, and route the original message (new code) back to the `dynrt` spec, returning the downstream reply unchanged; failures become an in-band `error` broadcast (unless `silent`) + an `execute_reply` with `status: "error"`; `shutdown_request` / `interrupt_request` answered per protocol; anything else is `InvalidRequest`"""

#### example(s)

```rust
use std::sync::Arc;

use dyn_rt_jupyter_protocol::application::{execute_request, reply_envelope};
use dyn_rt_jupyter_protocol::domain::{Channel, Message, msg};
use dyn_rt_jupyter_server::domain::server::{ExecutionContext, KernelBackend, KernelReply};
use dyn_rt_jupyter_server::error::ServerError;
use dyn_rt_key_router_kernel::adapters::kernel::DefaultKeyRouterKernel;
use dyn_rt_key_router_kernel::adapters::registry::DefaultLookupRegistry;
use dyn_rt_key_router_kernel::domain::kernel::{HASHMAP_PROCESSOR, LookupKey, ResolvedDirective};
use dyn_rt_key_router_kernel::domain::processor::LookupRegistry;
use dyn_rt_md_uri_router_kernel::domain::kernel::KernelRouter;
use dyn_rt_reflect::{EntityMap, box_reflect, entity_map};

// a stub router that asserts what it was asked to route, then answers ok
struct StubRouter;
#[async_trait::async_trait(?Send)]
impl KernelRouter for StubRouter {
    async fn route(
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
        assert!(code.contains("dynrt://fn-kernel/invoke"));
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

let registry: Arc<dyn LookupRegistry> = Arc::new(DefaultLookupRegistry::new());
registry
    .register_new(
        HASHMAP_PROCESSOR,
        "answer",
        LookupKey::new(42i64),
        ResolvedDirective::new("toml", "dynrt://fn-kernel/invoke", "fn_name = \"add\"\n"),
    )
    .unwrap();
let mut kernel = DefaultKeyRouterKernel::new(registry, Some(Arc::new(StubRouter)));

const F: &str = "\u{60}\u{60}\u{60}"; // three backticks, escaped so this doc's fences stay intact
let code = format!("{F}toml dynrt://key-router-kernel/lookup\nkey = 42\n{F}\n");
let reply = kernel
    .handle(&execute_request(&code, "c1", "s1", "tester"), &ExecutionContext::default()).await
    .unwrap();
assert_eq!(
    reply.reply.unwrap().envelope.header.msg_type,
    msg::EXECUTE_REPLY
);
assert_eq!(kernel.execution_count(), 1);
```

## `src/adapters/kernel/mod.rs`

The jupyter-server kernel adapters: a `KernelProvisioner` launching
[`DefaultKeyRouterKernel`](#defaultkeyroutekernel) middlewares under the `key-router` kernelspec, all sharing one registry + one
router slot (`default.rs` holds the kernel itself).

### `KEY_ROUTER_SPEC_NAME`, `KEY_ROUTER_URI_PATTERN`

- represent: the kernelspec name (`"key-router"`) and the URI pattern all op directives live under (`dynrt://key-router-kernel/**` — declared in the spec's `uri_patterns` metadata, which seeds the router's `UriKernelRegistry`)

### `KeyRouterProvisioner`

- represents: `new(registry: Arc<dyn LookupRegistry>)`; `registry()`, `set_router(router)`, `spec() -> KernelSpec`; `launch` rejects any other name with `UnknownKernel`

### `register_on`, `wire_router`

- represent: `register_on(&MdUriRouterKernelProvisioner, &KeyRouterProvisioner)` registers the spec so the `dynrt` router routes lookup directives here (and sessions can bind `key-router` directly); `wire_router(&server.kernels, &KeyRouterProvisioner)` wires the server-side router (over any `KernelManager`) into the shared slot after `compose_local_server`

#### example(s)

See the end-to-end example in [All directives this kernel understands (full
reference)](#all-directives-this-kernel-understands-full-reference) — it wires
`register_on` + `wire_router` + `compose_local_server` and executes a
jsonpath lookup cell through the full chain (`dynrt` -> `key-router` -> `dynrt`
-> `fn`) expecting `42`.

## `src/error.rs`

One closed error enum for the module (ADR 0002).

### `KeyRouterError`

- `Markdown { message }` — the code-cell markdown failed to parse/render (`From<MdDirectiveError>`)
- `LookupParse { message }` — payload parse failure, missing `key`, no lookup directive in the cell, or an unknown op path under the authority
- `UnknownProcessor { processor_type }` — the lookup `type` names no registered processor
- `UnknownReference { key }` — no registered entry matches the key under its processor
- `Registry { message }` — canonicalize failure or duplicate canonical key/name under `FailIfExists`; `From<PathRegistryError>` maps into this
- `NoRouter` — the kernel was launched without a router wired (call `wire_router`)
- `Payload { message }` — a directive body failed to (de)serialize as its declared format, or a resolved directive's URI is not absolute (typed builders in `src/adapters/directives.rs`)
- `Adapter(Box<dyn std::error::Error>)` — an underlying adapter failed (e.g. the downstream route); chained via `Error::source()`

#### example(s)

```rust
use dyn_rt_key_router_kernel::error::KeyRouterError;

let err = KeyRouterError::UnknownReference {
    key: "43".to_string(),
};
assert_eq!(err.to_string(), "no reference matches key '43'");

let err = KeyRouterError::UnknownProcessor {
    processor_type: "nope".to_string(),
};
assert_eq!(err.to_string(), "unknown lookup processor type: 'nope'");

let err = KeyRouterError::NoRouter;
assert_eq!(
    err.to_string(),
    "key-router-kernel has no router wired (call wire_router)"
);
```

## Setting up a key-router kernel, step by step

To set up a key-router-kernel you provide the parts in dependency order — each
step names the part, what it does, and the call:

1. **LookupRegistry** — the pointer table. Default:
   `Arc::new(DefaultLookupRegistry::new())` (ships the `hashmap` + `jsonpath`
   processors). Register entries with
   `registry.register_new("jsonpath", "add-ref", LookupKey::new("$.refs.add".to_string()), ResolvedDirective::new("toml", "dynrt://fn-kernel/invoke", "…"))`.
   Custom: implement the `LookupRegistry` port (or add a `LookupProcessor`).
2. **The kernel** — `DefaultKeyRouterKernel::new(registry, router)` (implements
   the composite `KeyRouterKernel` port + `KernelBackend`; the router may be
   `None` now and wired later). To write your own: implement `KernelBackend` +
   the three accessors and add `impl KeyRouterKernel for X {}` — the
   `resolve_cell` flow comes free.
3. **The provisioner** — `KeyRouterProvisioner::new(registry)` serves the
   `key-router` kernelspec, sharing one registry + one router slot across
   launched kernels.
4. **Plug into the router + compose** —
   `register_on(&router_provisioner, &kr_provisioner)` on a
   `MdUriRouterKernelProvisioner` (the spec's `uri_patterns` metadata seeds the
   router registry, so `dynrt://key-router-kernel/**` cells route here), then
   `let server = compose_local_server(router_provisioner);` and
   `wire_router(&server.kernels, &kr_provisioner);`.
5. **Drive it** — `DefaultJupyterClient::new(LocalTransport::new(server), session, user)`,
   `client.open_session("demo.ipynb", None).await` boots `dynrt`, and
   `client.execute(kernel_id, code, cell_id, session_id).await` runs a lookup cell:
   `dynrt` routes it to `key-router`, which injects the resolved directive and
   sends the cell back to `dynrt` for the next hop. The full executed chain
   (lookup → inject → fn leaf → `42`) is the example in
   [All directives this kernel understands](#all-directives-this-kernel-understands-full-reference).

Shared `.ipynb` fixtures for the modes live in `libs/testdata/key-router-kernel/`
(hashmap number key, jsonpath key in toml + json, unknown key, unknown
processor) — executed and cross-checked against the typed builders in
`tests/adapters/fixtures.rs`.
