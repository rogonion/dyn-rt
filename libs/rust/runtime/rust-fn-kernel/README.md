# dyn-rt-rust-fn-kernel

A jupyter-server **leaf kernel** that executes registered Rust functions named
by a `dynrt://rust-fn-kernel/invoke` directive in a routed code cell, with a
shared read-write session context manipulated via `dynrt://rust-fn-kernel/ctx/*`
directives. Routed by `dyn-rt-md-uri-router-kernel` (or session-bound directly
under the `rust-fn` kernelspec); never routes itself.

> The quarantined dot-tag predecessor (`dynrt.rust-fn-kernel.invoke`, built on
> `dyn-rt-md-directive-old` / `dyn-rt-md-router-kernel-old`) lives in
> [`../rust-fn-kernel-old`](../rust-fn-kernel-old).

Features:

- op-by-path directives under one authority: `dynrt://rust-fn-kernel/invoke` (fn call) and `dynrt://rust-fn-kernel/ctx/{get,set,delete,keys,reset}` (session context CRUD + reset)
- arguments of two types: `value` (a literal from the snippet, normalized to native reflect values) and `invocation` (the native value is produced by recursively calling another registered fn)
- a standalone, `Arc`-shareable **`FnRegistry`** (`register` / `remove` / `merge` / `call` / `names`), manageable in-program after the kernel is launched via `kernel.registry()`; registered fns are `Fn(&EntityMap args, &FnContext ctx) -> Result<Box<dyn Reflect>, RustFnError>` — read-write on ctx
- a shared **`FnContext`** session store whose methods are exactly the ctx directives — one implementation, two surfaces (cells via directives, code via fn args)
- in-process `kernel.invoke(name, args)` returns the real native value; over the wire each op emits an `execute_result` (or in-band `error`) iopub broadcast unless `silent`
- `RustFnProvisioner` (kernelspec `rust-fn`) + `register_on` to plug the spec into a `MdUriRouterKernelProvisioner` (its `uri_patterns` metadata seeds the router registry)

Use cases:

- exposing in-program Rust functions to notebook cells as a leaf kernel behind the router
- converters/validators: a converter fn stashes native values in ctx keyed by path, validator fns read them — the schema layer composes invoke/ctx directives through the router
- in-process execution where the caller wants the real native result, not a string

## Kernel classification: middleware vs endpoint

This crate is an **endpoint (leaf) kernel**. dyn-rt's kernel classification
grammar has exactly two classes (a behavioral distinction, not a different
port — both implement the server's `KernelBackend`):

- **middleware kernels** never execute a cell. They transform the request —
  stamp / inject / rewrite the code cell, update envelope metadata — and pass
  it on, typically back to the `dynrt` router for the next hop. The stamp chain
  (`?chain=…`) is their loop guard and record of the middleware path.
  `dyn-rt-md-uri-router-kernel` is the canonical middleware (routing by URI
  pattern); `jsonpath-router-kernel` (planned) is another (reference
  resolution).
- **endpoint (leaf) kernels** execute the cell and produce the outputs:
  `execute_result` / `error` iopub broadcasts + the `execute_reply`. They never
  route. This crate is one: it runs registered fns / ctx ops and emits the
  results; it never forwards the cell.

Why the distinction matters: a middleware's contract is "return the same or an
updated message onward" (it may also short-circuit with a reply), while an
endpoint's contract is "produce execution outputs". Both are ordinary server
kernels — session-bound or proxied identically — so the router treats them
uniformly; only their behavior differs.

## Contents

- [Kernel classification: middleware vs endpoint](#kernel-classification-middleware-vs-endpoint)
- [dyn-rt-rust-fn-kernel](#dyn-rt-rust-fn-kernel)
  - [Contents](#contents)
  - [Directives in code cells (`dyn-rt-md-directive`)](#directives-in-code-cells-dyn-rt-md-directive)
  - [All directives this kernel understands (full reference)](#all-directives-this-kernel-understands-full-reference)
    - [`/invoke` — call a registered fn](#invoke--call-a-registered-fn)
    - [`/ctx/set` — write the shared session context](#ctxset--write-the-shared-session-context)
    - [`/ctx/get` — read the context](#ctxget--read-the-context)
    - [`/ctx/delete` — remove a key](#ctxdelete--remove-a-key)
    - [`/ctx/keys` — list keys](#ctxkeys--list-keys)
    - [`/ctx/reset` — clear the whole context](#ctxreset--clear-the-whole-context)
    - [Combining ops in one cell, and error expectations](#combining-ops-in-one-cell-and-error-expectations)
  - [`src/domain/kernel.rs`](#srcdomainkernelrs)
    - [`KERNEL_AUTHORITY`, `INVOKE_URI`, `CTX_URI_PREFIX`, `CTX_OPS`](#kernel_authority-invoke_uri-ctx_uri_prefix-ctx_ops)
    - [`ARG_TYPE_VALUE`, `ARG_TYPE_INVOCATION`](#arg_type_value-arg_type_invocation)
    - [`InvokeSpec`](#invokespec)
      - [example(s)](#examples)
  - [`src/adapters/kernel.rs`](#srcadapterskernelrs)
    - [`RUST_FN_SPEC_NAME`, `RUST_FN_URI_PATTERN`](#rust_fn_spec_name-rust_fn_uri_pattern)
    - [`RustFnProvisioner`](#rustfnprovisioner)
    - [`register_on`](#register_on)
      - [example(s)](#examples-1)
  - [`src/application/kernel/registry.rs`](#srcapplicationkernelregistryrs)
    - [`RegisteredFn`](#registeredfn)
    - [`FnRegistry`](#fnregistry)
    - [`FnContext`](#fncontext)
      - [example(s)](#examples-2)
  - [`src/application/kernel/invoke.rs`](#srcapplicationkernelinvokers)
    - [`find_our_directive`, `op_path`, `is_invoke_path`, `ctx_op`](#find_our_directive-op_path-is_invoke_path-ctx_op)
    - [`parse_invoke`, `parse_snippet`](#parse_invoke-parse_snippet)
    - [`resolve_arguments`, `resolve_invoke`](#resolve_arguments-resolve_invoke)
    - [`to_native`](#to_native)
      - [example(s)](#examples-3)
  - [`src/application/kernel/rust_fn_kernel.rs`](#srcapplicationkernelrust_fn_kernelrs)
    - [`RustFnKernel`](#rustfnkernel)
      - [example(s)](#examples-4)
  - [`src/error.rs`](#srcerrorrs)
    - [`RustFnError`](#rustfnerror)
      - [example(s)](#examples-5)

## Directives in code cells (`dyn-rt-md-directive`)

A **directive** is a fenced code block in a code cell's markdown whose info
string is `<format> <absolute-URI>` (spaced) or `<format>?<absolute-URI>`
(url-like) — the URI (RFC 3986, parsed by `dyn-rt-uri`) is the request line,
the format token is the body's content type (required), the fenced literal is
the optional body. The generic machinery (extraction, `Directives` +
`DirectiveQuery`, serde payloads) lives in
[`dyn-rt-md-directive`](../md-directive). This kernel answers to directives
under the authority `rust-fn-kernel` — `/invoke` and `/ctx/<op>` — and the
md-uri-router-kernel routes them here by matching `dynrt://rust-fn-kernel/**`.

The same cell as markdown, as it would be written in a notebook code cell:

````markdown
```toml dynrt://rust-fn-kernel/ctx/set
key = "answer"
value = 42
```

```toml dynrt://rust-fn-kernel/invoke
fn_name = "read_ctx"
```
````

```rust
use dyn_rt_md_directive::application::extract;
use dyn_rt_rust_fn_kernel::application::kernel::{
    ctx_op, find_our_directive, is_invoke_path, op_path,
};

const F: &str = "\u{60}\u{60}\u{60}"; // three backticks, escaped so this doc's fences stay intact
let cell = format!(
    "{F}toml dynrt://rust-fn-kernel/ctx/set\nkey = \"answer\"\nvalue = 42\n{F}\n\n{F}toml dynrt://rust-fn-kernel/invoke\nfn_name = \"read_ctx\"\n{F}\n"
);

let set = extract(&cell).unwrap();
assert_eq!(set.len(), 2);
for d in set.as_slice() {
    if let Some(path) = op_path(d) {
        // a directive addressed to this kernel: classify the op by path
        let op = if is_invoke_path(&path) {
            "invoke".to_string()
        } else {
            format!("ctx/{}", ctx_op(&path).unwrap())
        };
        println!("{path} -> {op} (format {}, body {})", d.format, d.has_body());
    }
}
assert_eq!(find_our_directive(&set).unwrap().uri.to_uri_string(), "dynrt://rust-fn-kernel/ctx/set");
```

## All directives this kernel understands (full reference)

Every directive addressed to the authority `rust-fn-kernel` is processed, in
document order, within one execution (multiple directives per cell are fine).
The op is the URI **path**; the query/fragment are ignored. Payloads are tables
in the fence's format token — toml primary, json/yaml behind the `json`/`yaml`
features. Results come back as one `execute_result` iopub broadcast per op
(`data.text/plain` = the value's stable string), or an in-band `error` broadcast
on failure; the `execute_reply` carries `status` ok/error + `execution_count`.
`silent = true` suppresses the broadcasts but still executes.

### `/invoke` — call a registered fn

Body (required): a table with `fn_name` (string, required) and an optional
`arguments` table. Each argument is a table with a `type`:

- `type = "value"` + `value = …` — a literal from the snippet, normalized to a
  native reflect value (`to_native`: i64/f64/bool/String/seq/map).
- `type = "invocation"` + `fn_name = "…"` + optional nested `arguments` — the
  native value is produced by recursively resolving and calling that fn.

````markdown
```toml dynrt://rust-fn-kernel/invoke
fn_name = "add"

[arguments.a]
type = "invocation"
fn_name = "double"

[arguments.a.arguments.x]
type = "value"
value = 1

[arguments.b]
type = "value"
value = 2
```
````

### `/ctx/set` — write the shared session context

Body: `key` (string, required) + `value` (required, any payload value). Returns
the stored value.

````markdown
```toml dynrt://rust-fn-kernel/ctx/set
key = "answer"
value = 42
```
````

### `/ctx/get` — read the context

Body: `key` (required). Errors (`CtxError`) when the key is absent. Returns the
value.

````markdown
```toml dynrt://rust-fn-kernel/ctx/get
key = "answer"
```
````

### `/ctx/delete` — remove a key

Body: `key` (required). Returns `true`/`false` (whether an entry existed).

### `/ctx/keys` — list keys

No body needed. Returns the sorted key array.

````markdown
```toml dynrt://rust-fn-kernel/ctx/keys

```
````

### `/ctx/reset` — clear the whole context

No body needed. Returns `"reset"`.

### Combining ops in one cell, and error expectations

````markdown
```toml dynrt://rust-fn-kernel/ctx/set
key = "answer"
value = 40
```

```toml dynrt://rust-fn-kernel/invoke
fn_name = "add"

[arguments.a]
type = "invocation"
fn_name = "double"

[arguments.a.arguments.x]
type = "value"
value = 1

[arguments.b]
type = "value"
value = 2
```

```toml dynrt://rust-fn-kernel/ctx/keys

```
````

- ops run in document order: the cell above broadcasts `40`, then `4`
  (add(double(1)=2, 2)), then `["answer"]`; one `execute_reply` (status ok,
  execution_count 1).
- the FIRST error stops the cell (stop_on_error semantics): `error` broadcast
  - `status: "error"` reply.
- an unknown path under the authority (e.g. `dynrt://rust-fn-kernel/bogus`) →
  `InvokeParse` ("unknown op path"); a cell with NO `rust-fn-kernel` directive →
  `InvokeParse` ("no dynrt://rust-fn-kernel/* directive in cell"); unknown fn
  name → `UnknownFn` (unwrapped — resolution failed before any fn ran); a fn
  returning an error → wrapped in `FnFailed`; missing `fn_name`/`key`/`value` →
  `InvokeParse`/`CtxError`.
- registered fns receive the same ctx read-write: `Fn(&EntityMap args, &FnContext ctx)`.

```rust
use std::sync::Arc;

use dyn_rt_jupyter_protocol::application::execute_request;
use dyn_rt_jupyter_protocol::domain::msg;
use dyn_rt_jupyter_server::domain::server::{ExecutionContext, KernelBackend};
use dyn_rt_reflect::{EntityMap, box_reflect};
use dyn_rt_rust_fn_kernel::application::kernel::{FnContext, FnRegistry, RustFnKernel};

let registry = Arc::new(FnRegistry::new());
registry.register("add", |args: &EntityMap, _ctx: &FnContext| {
    let a = args.get("a").and_then(|v| v.reflect_scalar_i64()).unwrap_or(0);
    let b = args.get("b").and_then(|v| v.reflect_scalar_i64()).unwrap_or(0);
    Ok(box_reflect(a + b))
});
registry.register("double", |args: &EntityMap, _ctx: &FnContext| {
    let x = args.get("x").and_then(|v| v.reflect_scalar_i64()).unwrap_or(0);
    Ok(box_reflect(x * 2))
});
let mut kernel = RustFnKernel::new(Some(registry), None);

const F: &str = "\u{60}\u{60}\u{60}"; // three backticks, escaped so this doc's fences stay intact
// one cell: ctx/set, then invoke (invocation + value args), then ctx/keys
let code = format!(
    "{F}toml dynrt://rust-fn-kernel/ctx/set\nkey = \"answer\"\nvalue = 40\n{F}\n\n{F}toml dynrt://rust-fn-kernel/invoke\nfn_name = \"add\"\n\n[arguments.a]\ntype = \"invocation\"\nfn_name = \"double\"\n\n[arguments.a.arguments.x]\ntype = \"value\"\nvalue = 1\n\n[arguments.b]\ntype = \"value\"\nvalue = 2\n{F}\n\n{F}toml dynrt://rust-fn-kernel/ctx/keys\n{F}\n"
);
let req = execute_request(&code, "cell-1", "s1", "tester");
let reply = kernel.handle(&req, &ExecutionContext::default()).unwrap();
assert_eq!(reply.reply.as_ref().unwrap().envelope.header.msg_type, msg::EXECUTE_REPLY);
// three ops -> three execute_result broadcasts, in order
let results = reply
    .broadcasts
    .iter()
    .filter(|m| m.envelope.header.msg_type == msg::EXECUTE_RESULT)
    .count();
assert_eq!(results, 3);
assert_eq!(kernel.execution_count(), 1);
```

'''

## `src/domain/kernel.rs`

The op URIs the kernel answers to and the invoke model.

### `KERNEL_AUTHORITY`, `INVOKE_URI`, `CTX_URI_PREFIX`, `CTX_OPS`

- represent: the authority all op URIs live under (`rust-fn-kernel`), the invoke op `dynrt://rust-fn-kernel/invoke`, the ctx prefix `dynrt://rust-fn-kernel/ctx/`, and the five ctx ops (`get`/`set`/`delete`/`keys`/`reset`)

### `ARG_TYPE_VALUE`, `ARG_TYPE_INVOCATION`

- represent: the two argument table types — `value` (literal in the snippet) and `invocation` (native value from calling another registered fn, recursively)

### `InvokeSpec`

- represents: a parsed invoke payload — `fn_name: String` + the raw `arguments` table as a reflect tree (resolution happens in the application layer)

#### example(s)

```rust
use dyn_rt_rust_fn_kernel::domain::kernel::{
    ARG_TYPE_INVOCATION, ARG_TYPE_VALUE, CTX_OPS, CTX_URI_PREFIX, INVOKE_URI, KERNEL_AUTHORITY,
};

assert_eq!(KERNEL_AUTHORITY, "rust-fn-kernel");
assert_eq!(INVOKE_URI, "dynrt://rust-fn-kernel/invoke");
assert_eq!(CTX_URI_PREFIX, "dynrt://rust-fn-kernel/ctx/");
assert_eq!(CTX_OPS, ["get", "set", "delete", "keys", "reset"]);
assert_eq!(ARG_TYPE_VALUE, "value");
assert_eq!(ARG_TYPE_INVOCATION, "invocation");
```

## `src/adapters/kernel.rs`

The jupyter-server adapter: a `KernelProvisioner` launching `RustFnKernel`
leaves under the `rust-fn` kernelspec, all sharing one registry + ctx, plus
`register_on` for the md-uri-router-kernel provisioner.

### `RUST_FN_SPEC_NAME`, `RUST_FN_URI_PATTERN`

- represent: the kernelspec name (`"rust-fn"`) and the URI pattern all op directives live under (`dynrt://rust-fn-kernel/**` — declared in the spec's `uri_patterns` metadata, which seeds the router's `UriKernelRegistry`)

### `RustFnProvisioner`

- represents: `new(registry: Arc<FnRegistry>, ctx: FnContext)`; `registry()` / `ctx()` (manage the shared state even after launch); `spec() -> KernelSpec`; `launch` rejects any other name with `UnknownKernel`

### `register_on`

- represents: registers the `rust-fn` spec on a `MdUriRouterKernelProvisioner`, so the `dynrt` router kernel routes `dynrt://rust-fn-kernel/**` directives here AND sessions can bind `rust-fn` directly

#### example(s)

```rust
use std::sync::Arc;

use dyn_rt_jupyter_client::adapters::client::inprocess::InProcessTransport;
use dyn_rt_jupyter_client::application::client::JupyterClient;
use dyn_rt_jupyter_protocol::domain::msg;
use dyn_rt_jupyter_server::domain::server::{Content, ContentModel, KernelProvisioner};
use dyn_rt_md_uri_router_kernel::adapters::kernel::{
    MdUriRouterKernelProvisioner, compose_in_process_server,
};
use dyn_rt_reflect::{EntityMap, Reflect, box_reflect};
use dyn_rt_rust_fn_kernel::adapters::kernel::{RustFnProvisioner, register_on};
use dyn_rt_rust_fn_kernel::application::kernel::{FnContext, FnRegistry};

// the shared state: one registry + one session context for all kernel instances
let registry = Arc::new(FnRegistry::new());
registry.register("add", |args: &EntityMap, _ctx: &FnContext| {
    let a = args.get("a").and_then(|v| v.reflect_scalar_i64()).unwrap_or(0);
    let b = args.get("b").and_then(|v| v.reflect_scalar_i64()).unwrap_or(0);
    Ok(box_reflect(a + b))
});
let ctx = FnContext::new();

// plug the rust-fn spec into the router provisioner (seeds its pattern registry)
let router_provisioner = MdUriRouterKernelProvisioner::new();
register_on(&router_provisioner, registry.clone(), ctx.clone());
let server = compose_in_process_server(router_provisioner);
let client = JupyterClient::new(InProcessTransport::new(server), "client-session", "tester");

// a notebook with no kernelspec boots the "dynrt" router kernel by default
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

// a cell carrying the invoke directive is routed by the md-uri-router-kernel
// to the rust-fn leaf, which executes it
const F: &str = "\u{60}\u{60}\u{60}"; // three backticks, escaped so this doc's fences stay intact
let code = format!(
    "{F}toml dynrt://rust-fn-kernel/invoke\nfn_name = \"add\"\n\n[arguments.a]\ntype = \"value\"\nvalue = 20\n\n[arguments.b]\ntype = \"value\"\nvalue = 22\n{F}\n"
);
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

// the provisioner also works standalone (sessions binding rust-fn directly)
let provisioner = RustFnProvisioner::new(registry, ctx);
assert_eq!(RustFnProvisioner::spec().name, "rust-fn");
assert_eq!(provisioner.list_specs().unwrap().len(), 1);
```

## `src/application/kernel/registry.rs`

The standalone function registry + the shared session context — independent
objects, shareable via `Arc` across kernel instances.

### `RegisteredFn`

- represents: `Arc<dyn Fn(&EntityMap, &FnContext) -> Result<Box<dyn Reflect>, RustFnError>>` — resolved args plus the shared ctx (read-write), returning a native value

### `FnRegistry`

- methods: `new`, `register(name, f) -> bool` (true when replacing), `remove(name) -> bool`, `merge(&other) -> usize` (other wins on clashes), `call(name, args, ctx)`, `contains`, `names` (sorted), `len`, `is_empty`
- `call` returns `UnknownFn` unwrapped when the name is missing; errors returned by the fn itself are wrapped into `FnFailed { name, .. }`

### `FnContext`

- represents: the shared session store (`Arc<Mutex<EntityMap>>`; `Clone` shares it)
- methods: `get(key) -> Option<Box<dyn Reflect>>`, `set(key, value)`, `delete(key) -> bool`, `keys() -> Vec<String>` (sorted), `reset()`, `len`, `is_empty` — the same methods back the `ctx/*` directives

#### example(s)

```rust
use std::sync::Arc;

use dyn_rt_reflect::{EntityMap, Reflect, box_reflect, entity_map};
use dyn_rt_rust_fn_kernel::application::kernel::{FnContext, FnRegistry};
use dyn_rt_rust_fn_kernel::error::RustFnError;

fn get_i64(args: &EntityMap, key: &str) -> i64 {
    args.get(key).and_then(|v| v.reflect_scalar_i64()).unwrap_or(0)
}

let registry = FnRegistry::new();
registry.register("add", |args: &EntityMap, _ctx: &FnContext| {
    Ok(box_reflect(get_i64(args, "a") + get_i64(args, "b")))
});
// fns get the shared ctx read-write
registry.register("stash", |_args: &EntityMap, ctx: &FnContext| {
    ctx.set("stashed", box_reflect("yes".to_string()));
    Ok(box_reflect("ok".to_string()))
});

let ctx = FnContext::new();
let args = entity_map! { "a" => box_reflect(2i64), "b" => box_reflect(3i64) };
assert_eq!(registry.call("add", &args, &ctx).unwrap().reflect_scalar_i64(), Some(5));

registry.call("stash", &EntityMap::new(), &ctx).unwrap();
assert_eq!(ctx.get("stashed").and_then(|v| v.reflect_scalar_string()), Some("yes".to_string()));

// clones share the same store
let shared = ctx.clone();
shared.set("extra", box_reflect(true));
assert_eq!(ctx.keys(), vec!["extra".to_string(), "stashed".to_string()]);
assert!(ctx.delete("extra"));
ctx.reset();
assert!(ctx.is_empty());

// unknown name -> UnknownFn (not wrapped: no fn ran)
let outcome = registry.call("nope", &EntityMap::new(), &ctx);
assert!(matches!(outcome, Err(RustFnError::UnknownFn { .. })));

// sharing across kernel instances is just sharing the Arc
let shared_registry = Arc::new(registry);
assert!(shared_registry.contains("add"));
```

## `src/application/kernel/invoke.rs`

Directive discovery + invoke payload parsing + argument resolution, on top of
`dyn-rt-md-directive` extraction.

### `find_our_directive`, `op_path`, `is_invoke_path`, `ctx_op`

- represent: locating the first directive addressed to this kernel (authority `rust-fn-kernel`), its op path (`/invoke`, `/ctx/set`, …), and op classification

### `parse_invoke`, `parse_snippet`

- represent: parsing an invoke directive's body (its declared format, via reflect's deser helpers) into an `InvokeSpec` (requires string `fn_name`; `arguments` optional), and parsing any payload into a reflect tree

### `resolve_arguments`, `resolve_invoke`

- represent: resolving the `arguments` table into native values — `value` clones the literal subtree (normalized via `to_native`), `invocation` recursively resolves nested `arguments` and calls the registered `fn_name`; `resolve_invoke(spec, registry, ctx) -> (fn_name, args)` is the full execution input

### `to_native`

- represents: normalizing a snippet tree into native reflect values — scalars become `String`/`i64`/`f64`/`bool` (numeric/bool checked BEFORE string, which would stringify them), sequences become `Vec<Box<dyn Reflect>>`, maps become `EntityMap`

#### example(s)

```rust
use dyn_rt_md_directive::application::extract;
use dyn_rt_rust_fn_kernel::application::kernel::{
    FnContext, FnRegistry, ctx_op, find_our_directive, is_invoke_path, op_path, parse_invoke,
    resolve_invoke, to_native,
};

const F: &str = "\u{60}\u{60}\u{60}"; // three backticks, escaped so this doc's fences stay intact
let code = format!(
    "{F}toml dynrt://rust-fn-kernel/invoke\nfn_name = \"add\"\n\n[arguments.a]\ntype = \"value\"\nvalue = 2\n\n[arguments.b]\ntype = \"invocation\"\nfn_name = \"double\"\n\n[arguments.b.arguments.x]\ntype = \"value\"\nvalue = 21\n{F}\n"
);

let set = extract(&code).unwrap();
let d = find_our_directive(&set).unwrap();
let path = op_path(d).unwrap();
assert_eq!(path, "/invoke");
assert!(is_invoke_path(&path));
assert_eq!(ctx_op(&path), None);

let spec = parse_invoke(d).unwrap();
assert_eq!(spec.fn_name, "add");

let registry = FnRegistry::new();
registry.register("double", |args: &dyn_rt_reflect::EntityMap, _ctx: &FnContext| {
    let x = args.get("x").and_then(|v| v.reflect_scalar_i64()).unwrap_or(0);
    Ok(dyn_rt_reflect::box_reflect(x * 2))
});
let ctx = FnContext::new();
let (name, args) = resolve_invoke(&spec, &registry, &ctx).unwrap();
assert_eq!(name, "add");
assert_eq!(args.get("a").and_then(|v| v.reflect_scalar_i64()), Some(2));
assert_eq!(args.get("b").and_then(|v| v.reflect_scalar_i64()), Some(42)); // double(21)

// to_native: snippet trees come back as native types
let tree = dyn_rt_rust_fn_kernel::parse_snippet("toml", "x = 1\n").unwrap();
let native = to_native(&*tree);
let map = dyn_rt_reflect::as_map(&*native).unwrap();
let x = map
    .reflect_get(&dyn_rt_reflect::box_reflect("x".to_string()))
    .unwrap();
assert_eq!(x.reflect_scalar_i64(), Some(1));
```

## `src/application/kernel/rust_fn_kernel.rs`

The leaf kernel itself: a `KernelBackend` over a shared `Arc<FnRegistry>` +
`FnContext`.

### `RustFnKernel`

- represents: `new(registry: Option<Arc<FnRegistry>>, ctx: Option<FnContext>)` — `None` for fresh internal state
- accessors: `registry()`, `ctx()`, `invoke(fn_name, args)` (direct in-process call returning the native value), `execution_count()`, `interrupted()`, `shutdowns()`
- `handle` behavior: `execute_request` extracts the cell's directives and processes EVERY directive addressed to `dynrt://rust-fn-kernel/*` in document order (a cell can ctx/set then invoke in one execution), stopping at the first error; each op emits an `execute_result` iopub broadcast (or in-band `error`) unless `silent`, plus an `execute_reply` with ok/error status; `shutdown_request` / `interrupt_request` answered per protocol; anything else is `InvalidRequest`

#### example(s)

```rust
use std::sync::Arc;

use dyn_rt_jupyter_protocol::application::execute_request;
use dyn_rt_jupyter_protocol::domain::msg;
use dyn_rt_jupyter_server::domain::server::{ExecutionContext, KernelBackend};
use dyn_rt_reflect::{EntityMap, box_reflect};
use dyn_rt_rust_fn_kernel::application::kernel::{FnContext, FnRegistry, RustFnKernel};

let registry = Arc::new(FnRegistry::new());
registry.register("add", |args: &EntityMap, _ctx: &FnContext| {
    let a = args.get("a").and_then(|v| v.reflect_scalar_i64()).unwrap_or(0);
    let b = args.get("b").and_then(|v| v.reflect_scalar_i64()).unwrap_or(0);
    Ok(box_reflect(a + b))
});
registry.register("read_ctx", |_args: &EntityMap, ctx: &FnContext| {
    Ok(box_reflect(ctx.get("answer").and_then(|v| v.reflect_scalar_i64()).unwrap_or(-1)))
});
let mut kernel = RustFnKernel::new(Some(registry), None);

const F: &str = "\u{60}\u{60}\u{60}"; // three backticks, escaped so this doc's fences stay intact

// one cell: ctx/set then invoke — both processed in document order
let code = format!(
    "{F}toml dynrt://rust-fn-kernel/ctx/set\nkey = \"answer\"\nvalue = 42\n{F}\n\n{F}toml dynrt://rust-fn-kernel/invoke\nfn_name = \"read_ctx\"\n{F}\n"
);
let req = execute_request(&code, "cell-1", "s1", "tester");
let reply = kernel.handle(&req, &ExecutionContext::default()).unwrap();
assert_eq!(reply.reply.unwrap().envelope.header.msg_type, msg::EXECUTE_REPLY);
assert_eq!(reply.broadcasts.len(), 2); // execute_result for set + for invoke
assert_eq!(kernel.execution_count(), 1);

// in-process call returns the real native value
let v = kernel
    .invoke("add", &dyn_rt_reflect::entity_map! { "a" => box_reflect(1i64), "b" => box_reflect(2i64) })
    .unwrap();
assert_eq!(v.reflect_scalar_i64(), Some(3));

// unknown fn -> in-band error broadcast + error status
let bad = format!("{F}toml dynrt://rust-fn-kernel/invoke\nfn_name = \"nope\"\n{F}\n");
let reply = kernel
    .handle(&execute_request(&bad, "c2", "s1", "tester"), &ExecutionContext::default())
    .unwrap();
assert!(reply
    .broadcasts
    .iter()
    .any(|m| m.envelope.header.msg_type == msg::ERROR));
```

## `src/error.rs`

One closed error enum for the module (ADR 0002).

### `RustFnError`

- `Markdown { message }` — the code-cell markdown failed to parse (`From<MdDirectiveError>`)
- `InvokeParse { message }` — payload parse failure, missing `fn_name`/well-shaped `arguments`, no directive addressed to this kernel, or an unknown op path
- `UnknownFn { name }` — no function registered under this name (returned unwrapped by `call`: resolution failed before any fn ran)
- `ArgError { message }` — an argument could not be resolved (unknown `type`, missing field, bad nested invocation)
- `CtxError { message }` — a ctx directive failed (missing key/value, key not present)
- `FnFailed { name, message }` — a registered function returned an error (fn-returned errors are wrapped into this at `call` time)
- `Adapter(Box<dyn std::error::Error>)` — an underlying adapter failed; chained via `Error::source()`

#### example(s)

```rust
use dyn_rt_rust_fn_kernel::error::RustFnError;

let err = RustFnError::UnknownFn {
    name: "nope".to_string(),
};
assert_eq!(err.to_string(), "unknown fn: nope");

let err = RustFnError::CtxError {
    message: "ctx has no key 'missing'".to_string(),
};
assert_eq!(err.to_string(), "ctx error: ctx has no key 'missing'");

let err = RustFnError::FnFailed {
    name: "add".to_string(),
    message: "boom".to_string(),
};
assert_eq!(err.to_string(), "fn 'add' failed: boom");
```
