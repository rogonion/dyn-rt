# dyn-rt-fn-kernel

A jupyter-server **leaf kernel** that executes registered functions named by a
`dynrt://fn-kernel/invoke` directive in a routed code cell, with a shared
read-write session context manipulated via `dynrt://fn-kernel/ctx/*` directives.
Routed by `dyn-rt-md-uri-router-kernel` (or session-bound directly under the
`fn` kernelspec); never routes itself.

The crate is **language-neutral at the directive level**: the op URIs, the
payload grammar and the `.ipynb` testdata (`libs/testdata/fn-kernel/`) are shared
verbatim with other languages' fn-kernel ports (e.g. a TypeScript port). What is
Rust-specific is the DEFAULT registry of Rust closures — an adapter behind the
domain `FnRegistry` port, not the domain itself (ADR 0024).

Features:

- op-by-path directives under one authority: `dynrt://fn-kernel/invoke` (fn call) and `dynrt://fn-kernel/ctx/{get,set,delete,keys,reset}` (session context CRUD + reset)
- a composite domain port `FnKernel` (ADR 0024) defining what it means to BE a fn-kernel, with the whole execute flow as its default `execute_cell` method
- arguments of two types: `value` (a literal from the snippet, normalized to native reflect values) and `invocation` (the native value is produced by recursively calling another registered fn)
- a standalone, `Arc`-shareable **`FnRegistry` port** (`register` / `register_fn` / `remove` / `merge` / `call` / `names`) with the in-memory `DefaultFnRegistry` adapter, manageable in-program after the kernel is launched via `kernel.registry()`; registered fns are `Fn(&EntityMap args, &FnContext ctx) -> Result<Box<dyn Reflect>, FnKernelError>` — read-write on ctx
- a shared **`FnContext`** session store whose methods are exactly the ctx directives — one implementation, two surfaces (cells via directives, code via fn args)
- in-process `kernel.invoke(name, args)` returns the real native value; over the wire each op emits an `execute_result` (or in-band `error`) iopub broadcast unless `silent`
- `FnKernelProvisioner` (kernelspec `fn`) + `register_on` to plug the spec into a `MdUriRouterKernelProvisioner` (its `uri_patterns` metadata seeds the router registry)
- typed directive builders (`src/adapters/directives.rs`): `InvokePayload` / `CtxOp` + `CtxPayload` / `FnCell` construct and deconstruct directives without string concatenation, in toml/json/yaml; shared `.ipynb` fixtures in `libs/testdata/fn-kernel/` showcase the modes (invoke value/nested args, json/yaml formats, ctx ops, error cases)

Use cases:

- exposing in-program functions to notebook cells as a leaf kernel behind the router (in Rust: Rust fns; in TS: JS fns — same directives)
- schema-style programs: a converter fn stashes native values in ctx keyed by path, validator fns read them — such programs compose invoke/ctx directives through the router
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
  pattern); `key-router-kernel` is another (key-based reference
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

## What it means to be a fn-kernel

A fn-kernel is not one object — it is **one role port + one shared store +
the kernel engine**, bundled by **one composite port** (ADR 0024):

```
FnKernel  (composite port: what it means to BE a fn-kernel)
├── FnRegistry      the shared function registry (name -> RegisteredFn)
├── FnContext       the shared read-write session store
└── KernelBackend   the kernel engine (info / handle / interrupt / shutdown)
```

Each part, what it does, and where its full example lives:

### 1. `FnRegistry` — the function registry role port

- does: `register(name, RegisteredFn)` (plus the object-safe `register_fn`
  free-function convenience for closures), `remove`, `merge` (default method over
  `snapshot`), `call(name, args, ctx)`, `contains`, `names`, `len`.
  Override-able: the kernel holds an `Arc<dyn FnRegistry>` and exposes it.
- default: [`DefaultFnRegistry`](#defaultfnregistry) — an in-memory map of
  Rust closures (the Rust-specific part; another language port supplies its own
  registry behind the same port).

### 2. `FnContext` — the shared session context

- does: `get` / `set` / `delete` / `keys` / `reset` / `len` over an
  `Arc<Mutex<EntityMap>>`; `Clone` shares the store. The same methods back the
  `dynrt://fn-kernel/ctx/*` directives — one implementation, two surfaces.
- lives in the domain (it is a data shape): [`src/domain/ctx.rs`](#srcdomainctxrs).

### 3. `KernelBackend` — the kernel engine (shared with every kernel crate)

- methods: `info()`, `handle(request, ctx) -> KernelReply { reply, broadcasts }`,
  `interrupt()`, `shutdown(restart)`. The composite port's default
  `execute_cell` drives one `execute_request`.

### 4. `FnKernel` — the composite port that bundles 1–3

- `trait FnKernel: KernelBackend` with accessors `registry()` / `ctx()`, ctx-op
  helpers `run_ctx_op` / `run_ctx_op_fields`, and the default method
  `execute_cell(request, ctx, execution_count)` — the whole flow: extract the
  cell's directives, process EVERY one addressed to `dynrt://fn-kernel/*` in
  document order (`/invoke` calls a registered fn, `/ctx/<op>` runs the ctx op),
  stop at the first error, emit one `execute_result` / `error` iopub broadcast
  per op unless `silent`, and answer with the `execute_reply`. Any type
  implementing `KernelBackend` + the two accessors gets the flow with
  `impl FnKernel for X {}`.
- default adapter: [`DefaultFnKernel`](#defaultfnkernel) in
  `src/adapters/kernel/default.rs`.

## Contents

- [Kernel classification: middleware vs endpoint](#kernel-classification-middleware-vs-endpoint)
- [What it means to be a fn-kernel](#what-it-means-to-be-a-fn-kernel)
- [dyn-rt-fn-kernel](#dyn-rt-fn-kernel)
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
    - [`RegisteredFn`, `register_fn`](#registeredfn-register_fn)
    - [`FnRegistry` (port)](#fnregistry-port)
    - [`FnKernel` (composite port, ADR 0024)](#fnkernel-composite-port-adr-0024)
      - [example(s)](#examples)
  - [`src/domain/ctx.rs`](#srcdomainctxrs)
    - [`FnContext`](#fncontext)
      - [example(s)](#examples-1)
  - [`src/domain/invoke.rs`](#srcdomaininvokers)
    - [`find_our_directive`, `op_path`, `is_invoke_path`, `ctx_op`](#find_our_directive-op_path-is_invoke_path-ctx_op)
    - [`parse_invoke`, `parse_snippet`](#parse_invoke-parse_snippet)
    - [`resolve_arguments`, `resolve_invoke`](#resolve_arguments-resolve_invoke)
    - [`to_native`](#to_native)
    - [iopub message builders](#iopub-message-builders)
      - [example(s)](#examples-2)
  - [`src/adapters/registry.rs`](#srcadaptersregistryrs)
    - [`DefaultFnRegistry`](#defaultfnregistry)
      - [example(s)](#examples-3)
  - [`src/adapters/directives.rs`](#srcadaptersdirectivesrs)
    - [`InvokePayload`, `ArgumentPayload`](#invokepayload-argumentpayload)
    - [`CtxOp`, `CtxPayload`](#ctxop-ctxpayload)
    - [`FnCell`, `typed_directives`, `TypedDirective`](#fncell-typed_directives-typeddirective)
      - [example(s)](#examples-4)
  - [`src/adapters/kernel/mod.rs`](#srcadapterskernelmodrs)
    - [`FN_SPEC_NAME`, `FN_URI_PATTERN`](#fn_spec_name-fn_uri_pattern)
    - [`FnKernelProvisioner`](#fnkernelprovisioner)
    - [`register_on`](#register_on)
      - [example(s)](#examples-5)
  - [`src/adapters/kernel/default.rs`](#srcadapterskerneldefaultrs)
    - [`DefaultFnKernel`](#defaultfnkernel)
      - [example(s)](#examples-6)
  - [`src/error.rs`](#srcerrorrs)
    - [`FnKernelError`](#fnkernelerror)
      - [example(s)](#examples-7)
  - [Setting up a fn kernel, step by step](#setting-up-a-fn-kernel-step-by-step)

## Directives in code cells (`dyn-rt-md-directive`)

A **directive** is a fenced code block in a code cell's markdown whose info
string is `<format> <absolute-URI>` (spaced) or `<format>?<absolute-URI>`
(url-like) — the URI (RFC 3986, parsed by `dyn-rt-uri`) is the request line,
the format token is the body's content type (required), the fenced literal is
the optional body. The generic machinery (extraction, `Directives` +
`DirectiveQuery`, serde payloads) lives in
[`dyn-rt-md-directive`](../md-directive). This kernel answers to directives
under the authority `fn-kernel` — `/invoke` and `/ctx/<op>` — and the
md-uri-router-kernel routes them here by matching `dynrt://fn-kernel/**`.

The same cell as markdown, as it would be written in a notebook code cell:

````markdown
```toml dynrt://fn-kernel/ctx/set
key = "answer"
value = 42
```

```toml dynrt://fn-kernel/invoke
fn_name = "read_ctx"
```
````

```rust
use dyn_rt_md_directive::application::extract;
use dyn_rt_fn_kernel::domain::invoke::{ctx_op, find_our_directive, is_invoke_path, op_path};

const F: &str = "\u{60}\u{60}\u{60}"; // three backticks, escaped so this doc's fences stay intact
let cell = format!(
    "{F}toml dynrt://fn-kernel/ctx/set\nkey = \"answer\"\nvalue = 42\n{F}\n\n{F}toml dynrt://fn-kernel/invoke\nfn_name = \"read_ctx\"\n{F}\n"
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
assert_eq!(find_our_directive(&set).unwrap().uri.to_uri_string(), "dynrt://fn-kernel/ctx/set");
```

## All directives this kernel understands (full reference)

Every directive addressed to the authority `fn-kernel` is processed, in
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
```toml dynrt://fn-kernel/invoke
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
```toml dynrt://fn-kernel/ctx/set
key = "answer"
value = 42
```
````

### `/ctx/get` — read the context

Body: `key` (required). Errors (`CtxError`) when the key is absent. Returns the
value.

````markdown
```toml dynrt://fn-kernel/ctx/get
key = "answer"
```
````

### `/ctx/delete` — remove a key

Body: `key` (required). Returns `true`/`false` (whether an entry existed).

### `/ctx/keys` — list keys

No body needed. Returns the sorted key array.

````markdown
```toml dynrt://fn-kernel/ctx/keys

```
````

### `/ctx/reset` — clear the whole context

No body needed. Returns `"reset"`.

### Combining ops in one cell, and error expectations

````markdown
```toml dynrt://fn-kernel/ctx/set
key = "answer"
value = 40
```

```toml dynrt://fn-kernel/invoke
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

```toml dynrt://fn-kernel/ctx/keys

```
````

- ops run in document order: the cell above broadcasts `40`, then `4`
  (add(double(1)=2, 2)), then `["answer"]`; one `execute_reply` (status ok,
  execution_count 1).
- the FIRST error stops the cell (stop_on_error semantics): `error` broadcast
  - `status: "error"` reply.
- an unknown path under the authority (e.g. `dynrt://fn-kernel/bogus`) →
  `InvokeParse` ("unknown op path"); a cell with NO `fn-kernel` directive →
  `InvokeParse` ("no dynrt://fn-kernel/* directive in cell"); unknown fn
  name → `UnknownFn` (unwrapped — resolution failed before any fn ran); a fn
  returning an error → wrapped in `FnFailed`; missing `fn_name`/`key`/`value` →
  `InvokeParse`/`CtxError`.
- registered fns receive the same ctx read-write: `Fn(&EntityMap args, &FnContext ctx)`.

```rust
use std::sync::Arc;

use dyn_rt_jupyter_protocol::application::execute_request;
use dyn_rt_jupyter_protocol::domain::msg;
use dyn_rt_jupyter_server::domain::server::{ExecutionContext, KernelBackend};
use dyn_rt_reflect::{EntityMap, Reflect, box_reflect};
use dyn_rt_fn_kernel::adapters::kernel::DefaultFnKernel;
use dyn_rt_fn_kernel::adapters::registry::DefaultFnRegistry;
use dyn_rt_fn_kernel::domain::ctx::FnContext;
use dyn_rt_fn_kernel::domain::kernel::{FnKernel, register_fn};

let registry: Arc<dyn dyn_rt_fn_kernel::domain::kernel::FnRegistry> = Arc::new(DefaultFnRegistry::new());
register_fn(registry.as_ref(), "add", |args: &EntityMap, _ctx: &FnContext| {
    let a = args.get("a").and_then(|v| v.reflect_scalar_i64()).unwrap_or(0);
    let b = args.get("b").and_then(|v| v.reflect_scalar_i64()).unwrap_or(0);
    Ok(box_reflect(a + b))
});
register_fn(registry.as_ref(), "double", |args: &EntityMap, _ctx: &FnContext| {
    let x = args.get("x").and_then(|v| v.reflect_scalar_i64()).unwrap_or(0);
    Ok(box_reflect(x * 2))
});
let mut kernel = DefaultFnKernel::new(Some(registry), None);

const F: &str = "\u{60}\u{60}\u{60}"; // three backticks, escaped so this doc's fences stay intact
// one cell: ctx/set, then invoke (invocation + value args), then ctx/keys
let code = format!(
    "{F}toml dynrt://fn-kernel/ctx/set\nkey = \"answer\"\nvalue = 40\n{F}\n\n{F}toml dynrt://fn-kernel/invoke\nfn_name = \"add\"\n\n[arguments.a]\ntype = \"invocation\"\nfn_name = \"double\"\n\n[arguments.a.arguments.x]\ntype = \"value\"\nvalue = 1\n\n[arguments.b]\ntype = \"value\"\nvalue = 2\n{F}\n\n{F}toml dynrt://fn-kernel/ctx/keys\n{F}\n"
);
let req = execute_request(&code, "cell-1", "s1", "tester");
let reply = kernel.handle(&req, &ExecutionContext::default()).await.unwrap();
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

## `src/domain/kernel.rs`

The op URIs the kernel answers to, the invoke model, and the two ports — the
`FnRegistry` role port and the composite `FnKernel` port (ADR 0024).

### `KERNEL_AUTHORITY`, `INVOKE_URI`, `CTX_URI_PREFIX`, `CTX_OPS`

- represent: the authority all op URIs live under (`fn-kernel`), the invoke op `dynrt://fn-kernel/invoke`, the ctx prefix `dynrt://fn-kernel/ctx/`, and the five ctx ops (`get`/`set`/`delete`/`keys`/`reset`)

### `ARG_TYPE_VALUE`, `ARG_TYPE_INVOCATION`

- represent: the two argument table types — `value` (literal in the snippet) and `invocation` (native value from calling another registered fn, recursively)

### `InvokeSpec`

- represents: a parsed invoke payload — `fn_name: String` + the raw `arguments` table as a reflect tree (resolution happens in the execute flow)

### `RegisteredFn`, `register_fn`

- `RegisteredFn` = `Arc<dyn Fn(&EntityMap, &FnContext) -> Result<Box<dyn Reflect>, FnKernelError>>` — resolved args plus the shared ctx (read-write), returning a native value. In Rust these are Rust closures; another language port's `RegisteredFn` holds its own callables — same shape, same directives
- `register_fn(&registry, name, closure)` — object-safe convenience free function wrapping a closure in the `Arc` (a generic trait method would make `FnRegistry` not dyn-compatible)

### `FnRegistry` (port)

- represents: the shared function registry. Methods: `register(name, RegisteredFn) -> bool` (true when replacing), `remove(name) -> bool`, `snapshot() -> Vec<(String, RegisteredFn)>`, `merge(&dyn FnRegistry) -> usize` (default over `snapshot`; other wins on clashes), `call(name, args, ctx)`, `contains`, `names` (sorted), `len`, `is_empty`
- `call` returns `UnknownFn` unwrapped when the name is missing; errors returned by the fn itself are wrapped into `FnFailed { name, .. }` (that wrapping lives in the default adapter)
- default impl: [`DefaultFnRegistry`](#defaultfnregistry) in `src/adapters/registry.rs`

### `FnKernel` (composite port, ADR 0024)

- `trait FnKernel: KernelBackend` — what it means to BE a fn-kernel (an endpoint leaf that executes; never routes). Accessors: `registry() -> &Arc<dyn FnRegistry>`, `ctx() -> &FnContext`
- default methods: `run_ctx_op(op, directive)` / `run_ctx_op_fields(op, key, value)` (the ctx-op semantics shared with `FnContext`), and `execute_cell(request, ctx, execution_count)` — the whole execute flow: extract the cell's directives, process every `dynrt://fn-kernel/*` directive in document order, stop at the first error, broadcast one `execute_result`/`error` per op unless `silent`, answer with the `execute_reply`
- default impl: [`DefaultFnKernel`](#defaultfnkernel) in `src/adapters/kernel/default.rs`

#### example(s)

```rust
use dyn_rt_fn_kernel::domain::kernel::{
    ARG_TYPE_INVOCATION, ARG_TYPE_VALUE, CTX_OPS, CTX_URI_PREFIX, INVOKE_URI, KERNEL_AUTHORITY,
};

assert_eq!(KERNEL_AUTHORITY, "fn-kernel");
assert_eq!(INVOKE_URI, "dynrt://fn-kernel/invoke");
assert_eq!(CTX_URI_PREFIX, "dynrt://fn-kernel/ctx/");
assert_eq!(CTX_OPS, ["get", "set", "delete", "keys", "reset"]);
assert_eq!(ARG_TYPE_VALUE, "value");
assert_eq!(ARG_TYPE_INVOCATION, "invocation");
```

## `src/domain/ctx.rs`

The shared session [`FnContext`] — a domain data shape, not a port: the kernel
holds one and the ctx directives are its methods.

### `FnContext`

- represents: the shared session store (`Arc<Mutex<EntityMap>>`; `Clone` shares it)
- methods: `get(key) -> Option<Box<dyn Reflect>>`, `set(key, value)`, `delete(key) -> bool`, `keys() -> Vec<String>` (sorted), `reset()`, `len`, `is_empty` — the same methods back the `ctx/*` directives, and the same object is passed to every registered fn (read-write)

#### example(s)

```rust
use dyn_rt_reflect::{Reflect, box_reflect};
use dyn_rt_fn_kernel::domain::ctx::FnContext;

let ctx = FnContext::new();
ctx.set("answer", box_reflect(42i64));
ctx.set("name", box_reflect("dynrt".to_string()));
assert_eq!(ctx.get("answer").and_then(|v| v.reflect_scalar_i64()), Some(42));

// clones share the same store
let shared = ctx.clone();
shared.set("extra", box_reflect(true));
assert_eq!(ctx.keys(), vec!["answer".to_string(), "extra".to_string(), "name".to_string()]);
assert!(ctx.delete("name").await);
ctx.reset();
assert!(ctx.is_empty());
```

## `src/domain/invoke.rs`

The `dynrt://fn-kernel/*` directive GRAMMAR: discovery + invoke payload
parsing + argument resolution, on top of `dyn-rt-md-directive` extraction, plus
the iopub message builders the execute flow broadcasts.

### `find_our_directive`, `op_path`, `is_invoke_path`, `ctx_op`

- represent: locating the first directive addressed to this kernel (authority `fn-kernel`), its op path (`/invoke`, `/ctx/set`, …), and op classification

### `parse_invoke`, `parse_snippet`

- represent: parsing an invoke directive's body (its declared format, via reflect's deser helpers) into an `InvokeSpec` (requires string `fn_name`; `arguments` optional), and parsing any payload into a reflect tree

### `resolve_arguments`, `resolve_invoke`

- represent: resolving the `arguments` table into native values — `value` clones the literal subtree (normalized via `to_native`), `invocation` recursively resolves nested `arguments` and calls the registered `fn_name`; `resolve_invoke(spec, registry, ctx) -> (fn_name, args)` is the full execution input

### `to_native`

- represents: normalizing a snippet tree into native reflect values — scalars become `String`/`i64`/`f64`/`bool` (numeric/bool checked BEFORE string, which would stringify them), sequences become `Vec<Box<dyn Reflect>>`, maps become `EntityMap`

### iopub message builders

- `execute_result_msg(request, count, value)` — an `execute_result` broadcast carrying `data.text/plain` = the value's stable string
- `error_msg(request, err)` — an in-band `error` broadcast (`ename`/`evalue`/`traceback`)

#### example(s)

```rust
use dyn_rt_md_directive::application::extract;
use dyn_rt_fn_kernel::adapters::registry::DefaultFnRegistry;
use dyn_rt_fn_kernel::domain::ctx::FnContext;
use dyn_rt_fn_kernel::domain::invoke::{
    ctx_op, find_our_directive, is_invoke_path, op_path, parse_invoke, resolve_invoke, to_native,
};
use dyn_rt_fn_kernel::domain::kernel::register_fn;

const F: &str = "\u{60}\u{60}\u{60}"; // three backticks, escaped so this doc's fences stay intact
let code = format!(
    "{F}toml dynrt://fn-kernel/invoke\nfn_name = \"add\"\n\n[arguments.a]\ntype = \"value\"\nvalue = 2\n\n[arguments.b]\ntype = \"invocation\"\nfn_name = \"double\"\n\n[arguments.b.arguments.x]\ntype = \"value\"\nvalue = 21\n{F}\n"
);

let set = extract(&code).unwrap();
let d = find_our_directive(&set).unwrap();
let path = op_path(d).unwrap();
assert_eq!(path, "/invoke");
assert!(is_invoke_path(&path));
assert_eq!(ctx_op(&path), None);

let spec = parse_invoke(d).unwrap();
assert_eq!(spec.fn_name, "add");

let registry = DefaultFnRegistry::new();
register_fn(&registry, "double", |args: &dyn_rt_reflect::EntityMap, _ctx: &FnContext| {
    let x = args.get("x").and_then(|v| v.reflect_scalar_i64()).unwrap_or(0);
    Ok(dyn_rt_reflect::box_reflect(x * 2))
});
let ctx = FnContext::new();
let (name, args) = resolve_invoke(&spec, &registry, &ctx).unwrap();
assert_eq!(name, "add");
assert_eq!(args.get("a").and_then(|v| v.reflect_scalar_i64()), Some(2));
assert_eq!(args.get("b").and_then(|v| v.reflect_scalar_i64()), Some(42)); // double(21)

// to_native: snippet trees come back as native types
let tree = dyn_rt_fn_kernel::parse_snippet("toml", "x = 1\n").unwrap();
let native = to_native(&*tree);
let map = dyn_rt_reflect::as_map(&*native).unwrap();
let x = map
    .reflect_get(&dyn_rt_reflect::box_reflect("x".to_string()))
    .unwrap();
assert_eq!(x.reflect_scalar_i64(), Some(1));
```

## `src/adapters/registry.rs`

The DEFAULT [`FnRegistry`](src-domain-kernel-rs) adapter: an in-memory
`Mutex<HashMap<String, RegisteredFn>>` of Rust closures — shareable via `Arc`
across kernel instances.

### `DefaultFnRegistry`

- represents: the default in-memory registry — `new()`, and the whole `FnRegistry` port: `register` (true when replacing), `remove`, `snapshot`, `merge`, `call`, `contains`, `names` (sorted), `len`, `is_empty`
- `call` returns `UnknownFn` unwrapped when the name is missing; errors returned by the fn itself are wrapped into `FnFailed { name, .. }`
- helpers: `arg_i64(args, key)`, `str_value(s)` (test/example conveniences)

#### example(s)

```rust
use std::sync::Arc;

use dyn_rt_reflect::{EntityMap, Reflect, box_reflect, entity_map};
use dyn_rt_fn_kernel::adapters::registry::DefaultFnRegistry;
use dyn_rt_fn_kernel::domain::ctx::FnContext;
use dyn_rt_fn_kernel::domain::kernel::{FnRegistry, register_fn};
use dyn_rt_fn_kernel::error::FnKernelError;

fn get_i64(args: &EntityMap, key: &str) -> i64 {
    args.get(key).await.and_then(|v| v.reflect_scalar_i64()).unwrap_or(0)
}

let registry = DefaultFnRegistry::new();
register_fn(&registry, "add", |args: &EntityMap, _ctx: &FnContext| {
    Ok(box_reflect(get_i64(args, "a") + get_i64(args, "b")))
});
// fns get the shared ctx read-write
register_fn(&registry, "stash", |_args: &EntityMap, ctx: &FnContext| {
    ctx.set("stashed", box_reflect("yes".to_string()));
    Ok(box_reflect("ok".to_string()))
});

let ctx = FnContext::new();
let args = entity_map! { "a" => box_reflect(2i64), "b" => box_reflect(3i64) };
assert_eq!(registry.call("add", &args, &ctx).unwrap().reflect_scalar_i64(), Some(5));

registry.call("stash", &EntityMap::new(), &ctx).unwrap();
assert_eq!(ctx.get("stashed").and_then(|v| v.reflect_scalar_string()), Some("yes".to_string()));

// unknown name -> UnknownFn (not wrapped: no fn ran)
let outcome = registry.call("nope", &EntityMap::new(), &ctx);
assert!(matches!(outcome, Err(FnKernelError::UnknownFn { .. })));

// sharing across kernel instances is just sharing the Arc
let shared_registry: Arc<dyn FnRegistry> = Arc::new(registry);
assert!(shared_registry.contains("add"));
```

## `src/adapters/directives.rs`

Typed construction + deconstruction of fn-kernel directives (feature-gated
`toml`/`yaml`/`json`; serde + serde_json imported ONLY here — ADR 0002/0003),
on top of `dyn-rt-md-directive`'s `directive_serde` adapter. Build code cells
from typed structs — no string concatenation — and read them back typed.

### `InvokePayload`, `ArgumentPayload`

- represent: the typed body of `dynrt://fn-kernel/invoke` — `fn_name` + a sorted `arguments` map; `ArgumentPayload` is the serde-tagged (`type = "value"` / `"invocation"`) enum with `value: PayloadValue` (a `serde_json::Value`) or `fn_name` + nested `arguments`
- build: `InvokePayload::new("add").arg_value("a", &2i64)?.arg_invocation("b", "double", args)` → `to_directive(format)` / `to_fence(format)`; read: `from_directive(&d)` / `from_cell(code)`; bridge to execution: `to_invoke_spec()` → domain `resolve_invoke`
- `invoke_uri()` — the parsed invoke URI

### `CtxOp`, `CtxPayload`

- `CtxOp` — the five ctx ops typed (`Get`/`Set`/`Delete`/`Keys`/`Reset`), with `as_str`/`from_op_name`/`uri()`/`to_directive(payload, format)` (None payload = pure-URI fence for keys/reset) / `from_directive(&d) -> (CtxOp, Option<CtxPayload>)`
- `CtxPayload` — `{ key, value }` with constructors `get(key)` / `set(key, &value)` / `delete(key)`

### `FnCell`, `typed_directives`, `TypedDirective`

- `FnCell` — compose directives into one code-cell markdown: `.ctx(op, payload, format)` / `.invoke(&payload, format)` / `.directive(d)` → `to_markdown()`; the inverse is `Directives::from_code(cell)`
- `typed_directives(&set)` — every fn-kernel directive of a parsed cell as `(Directive, TypedDirective::{Invoke(..), Ctx(..)})` in document order

#### example(s)

````rust
use dyn_rt_md_directive::application::Directives;
use dyn_rt_fn_kernel::adapters::directives::{
    CtxOp, CtxPayload, FnCell, InvokePayload, TypedDirective, typed_directives,
};

// build a whole cell typed — no string concatenation
let cell = FnCell::new()
    .ctx(CtxOp::Set, Some(&CtxPayload::set("answer", &40i64).unwrap()), "toml")
    .unwrap()
    .invoke(
        &InvokePayload::new("add")
            .arg_value("a", &2i64)
            .unwrap()
            .arg_value("b", &3i64)
            .unwrap(),
        "toml",
    )
    .unwrap()
    .ctx(CtxOp::Keys, None, "toml")
    .unwrap()
    .to_markdown();
assert!(cell.contains("```toml dynrt://fn-kernel/ctx/set"));
assert!(cell.contains("```toml dynrt://fn-kernel/invoke"));
assert!(cell.contains("```toml dynrt://fn-kernel/ctx/keys"));

// read the cell back typed
let set = Directives::from_code(&cell).unwrap();
let typed = typed_directives(&set).unwrap();
assert_eq!(typed.len(), 3);
assert!(matches!(&typed[1].1, TypedDirective::Invoke(p) if p.fn_name == "add" && p.arguments.len() == 2));

// single-directive round-trip in another format (json)
let payload = InvokePayload::new("add").arg_value("a", &2i64).unwrap();
let directive = payload.to_directive("json").unwrap();
assert_eq!(directive.format, "json");
assert_eq!(InvokePayload::from_directive(&directive).unwrap(), payload);
````

## `src/adapters/kernel/mod.rs`

The jupyter-server kernel adapters: a `KernelProvisioner` launching
[`DefaultFnKernel`](#defaultfnkernel) leaves under the `fn`
kernelspec, all sharing one registry + ctx, plus `register_on` for the
md-uri-router-kernel provisioner (`default.rs` holds the kernel itself).

### `FN_SPEC_NAME`, `FN_URI_PATTERN`

- represent: the kernelspec name (`"fn"`) and the URI pattern all op directives live under (`dynrt://fn-kernel/**` — declared in the spec's `uri_patterns` metadata, which seeds the router's `UriKernelRegistry`)

### `FnKernelProvisioner`

- represents: `new(registry: Arc<dyn FnRegistry>, ctx: FnContext)`; `registry()` / `ctx()` (manage the shared state even after launch); `spec() -> KernelSpec`; `launch` rejects any other name with `UnknownKernel`

### `register_on`

- represents: registers the `fn` spec on a `MdUriRouterKernelProvisioner`, so the `dynrt` router kernel routes `dynrt://fn-kernel/**` directives here AND sessions can bind `fn` directly

#### example(s)

```rust
use std::sync::Arc;

use dyn_rt_jupyter_client::adapters::client::local::LocalTransport;
use dyn_rt_jupyter_client::DefaultJupyterClient;
use dyn_rt_jupyter_protocol::domain::msg;
use dyn_rt_jupyter_server::domain::server::{Content, ContentModel, KernelProvisioner};
use dyn_rt_md_uri_router_kernel::adapters::kernel::{
    MdUriRouterKernelProvisioner, compose_local_server,
};
use dyn_rt_reflect::{EntityMap, Reflect, box_reflect};
use dyn_rt_fn_kernel::adapters::kernel::{FnKernelProvisioner, register_on};
use dyn_rt_fn_kernel::adapters::registry::DefaultFnRegistry;
use dyn_rt_fn_kernel::domain::ctx::FnContext;
use dyn_rt_fn_kernel::domain::kernel::{FnRegistry, register_fn};

// the shared state: one registry + one session context for all kernel instances
let registry: Arc<dyn FnRegistry> = Arc::new(DefaultFnRegistry::new());
register_fn(registry.as_ref(), "add", |args: &EntityMap, _ctx: &FnContext| {
    let a = args.get("a").and_then(|v| v.reflect_scalar_i64()).unwrap_or(0);
    let b = args.get("b").and_then(|v| v.reflect_scalar_i64()).unwrap_or(0);
    Ok(box_reflect(a + b))
});
let ctx = FnContext::new();

// plug the fn spec into the router provisioner (seeds its pattern registry)
let router_provisioner = MdUriRouterKernelProvisioner::new();
register_on(&router_provisioner, registry.clone(), ctx.clone());
let server = compose_local_server(router_provisioner);
let client = DefaultJupyterClient::new(LocalTransport::new(server), "client-session", "tester");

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
    ).await
    .unwrap();
let session = client.open_session("demo.ipynb", None).await.unwrap();
assert_eq!(session.kernel.name, "dynrt");

// a cell carrying the invoke directive is routed by the md-uri-router-kernel
// to the fn leaf, which executes it
const F: &str = "\u{60}\u{60}\u{60}"; // three backticks, escaped so this doc's fences stay intact
let code = format!(
    "{F}toml dynrt://fn-kernel/invoke\nfn_name = \"add\"\n\n[arguments.a]\ntype = \"value\"\nvalue = 20\n\n[arguments.b]\ntype = \"value\"\nvalue = 22\n{F}\n"
);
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

// the provisioner also works standalone (sessions binding fn directly)
let provisioner = FnKernelProvisioner::new(registry, ctx);
assert_eq!(FnKernelProvisioner::spec().name, "fn");
assert_eq!(provisioner.list_specs().unwrap().len(), 1);
```

## `src/adapters/kernel/default.rs`

The DEFAULT [`FnKernel`](#fnkernel-composite-port-adr-0024) adapter: the leaf kernel itself.
The execute flow is the composite port's default `execute_cell`; this adapter
adds the concrete registry default, the bookkeeping counters, and the
`KernelBackend` glue.

### `DefaultFnKernel`

- represents: `new(registry: Option<Arc<dyn FnRegistry>>, ctx: Option<FnContext>)` — `None` for fresh internal state (a `DefaultFnRegistry` + empty ctx)
- accessors: `registry()` / `ctx()` (the `FnKernel` port), `registry_handle()` / `ctx_handle()` (cloneable handles), `invoke(fn_name, args)` (direct in-process call returning the native value), `execution_count()`, `interrupted()`, `shutdowns()`
- `handle` behavior: `execute_request` runs the port's default `execute_cell` — every directive addressed to `dynrt://fn-kernel/*` is processed in document order (a cell can ctx/set then invoke in one execution), stopping at the first error; each op emits an `execute_result` iopub broadcast (or in-band `error`) unless `silent`, plus an `execute_reply` with ok/error status; `shutdown_request` / `interrupt_request` answered per protocol; anything else is `InvalidRequest`

#### example(s)

```rust
use std::sync::Arc;

use dyn_rt_jupyter_protocol::application::execute_request;
use dyn_rt_jupyter_protocol::domain::msg;
use dyn_rt_jupyter_server::domain::server::{ExecutionContext, KernelBackend};
use dyn_rt_reflect::{EntityMap, Reflect, box_reflect};
use dyn_rt_fn_kernel::adapters::kernel::DefaultFnKernel;
use dyn_rt_fn_kernel::adapters::registry::DefaultFnRegistry;
use dyn_rt_fn_kernel::domain::ctx::FnContext;
use dyn_rt_fn_kernel::domain::kernel::{FnKernel, FnRegistry, register_fn};

let registry: Arc<dyn FnRegistry> = Arc::new(DefaultFnRegistry::new());
register_fn(registry.as_ref(), "add", |args: &EntityMap, _ctx: &FnContext| {
    let a = args.get("a").and_then(|v| v.reflect_scalar_i64()).unwrap_or(0);
    let b = args.get("b").and_then(|v| v.reflect_scalar_i64()).unwrap_or(0);
    Ok(box_reflect(a + b))
});
register_fn(registry.as_ref(), "read_ctx", |_args: &EntityMap, ctx: &FnContext| {
    Ok(box_reflect(ctx.get("answer").and_then(|v| v.reflect_scalar_i64()).unwrap_or(-1)))
});
let mut kernel = DefaultFnKernel::new(Some(registry), None);

const F: &str = "\u{60}\u{60}\u{60}"; // three backticks, escaped so this doc's fences stay intact

// one cell: ctx/set then invoke — both processed in document order
let code = format!(
    "{F}toml dynrt://fn-kernel/ctx/set\nkey = \"answer\"\nvalue = 42\n{F}\n\n{F}toml dynrt://fn-kernel/invoke\nfn_name = \"read_ctx\"\n{F}\n"
);
let req = execute_request(&code, "cell-1", "s1", "tester");
let reply = kernel.handle(&req, &ExecutionContext::default()).await.unwrap();
assert_eq!(reply.reply.unwrap().envelope.header.msg_type, msg::EXECUTE_REPLY);
assert_eq!(reply.broadcasts.len(), 2); // execute_result for set + for invoke
assert_eq!(kernel.execution_count(), 1);

// in-process call returns the real native value
let v = kernel
    .invoke("add", &dyn_rt_reflect::entity_map! { "a" => box_reflect(1i64), "b" => box_reflect(2i64) })
    .unwrap();
assert_eq!(v.reflect_scalar_i64(), Some(3));

// unknown fn -> in-band error broadcast + error status
let bad = format!("{F}toml dynrt://fn-kernel/invoke\nfn_name = \"nope\"\n{F}\n");
let reply = kernel
    .handle(&execute_request(&bad, "c2", "s1", "tester"), &ExecutionContext::default()).await
    .unwrap();
assert!(reply
    .broadcasts
    .iter()
    .any(|m| m.envelope.header.msg_type == msg::ERROR));
```

## `src/error.rs`

One closed error enum for the module (ADR 0002).

### `FnKernelError`

- `Markdown { message }` — the code-cell markdown failed to parse (`From<MdDirectiveError>`)
- `InvokeParse { message }` — payload parse failure, missing `fn_name`/well-shaped `arguments`, no directive addressed to this kernel, or an unknown op path
- `UnknownFn { name }` — no function registered under this name (returned unwrapped by `call`: resolution failed before any fn ran)
- `ArgError { message }` — an argument could not be resolved (unknown `type`, missing field, bad nested invocation)
- `CtxError { message }` — a ctx directive failed (missing key/value, key not present)
- `FnFailed { name, message }` — a registered function returned an error (fn-returned errors are wrapped into this at `call` time)
- `Adapter(Box<dyn std::error::Error>)` — an underlying adapter failed; chained via `Error::source()`

#### example(s)

```rust
use dyn_rt_fn_kernel::error::FnKernelError;

let err = FnKernelError::UnknownFn {
    name: "nope".to_string(),
};
assert_eq!(err.to_string(), "unknown fn: nope");

let err = FnKernelError::CtxError {
    message: "ctx has no key 'missing'".to_string(),
};
assert_eq!(err.to_string(), "ctx error: ctx has no key 'missing'");

let err = FnKernelError::FnFailed {
    name: "add".to_string(),
    message: "boom".to_string(),
};
assert_eq!(err.to_string(), "fn 'add' failed: boom");
```

## Setting up a fn kernel, step by step

To set up a fn-kernel you provide the parts in dependency order — each step
names the part, what it does, and the call:

1. **FnRegistry** — the function registry. Default:
   `Arc::new(DefaultFnRegistry::new())` (Rust closures via
   `register_fn(&registry, "add", |args, ctx| …)`). Custom: implement the
   `FnRegistry` port (e.g. a remote fn service).
2. **FnContext** — the shared session store. Default: `FnContext::new()`
   (`Clone` shares the store).
3. **The kernel** — `DefaultFnKernel::new(Some(registry), Some(ctx))`
   (implements the composite `FnKernel` port + `KernelBackend`; `None` args
   create fresh internal state). To write your own fn kernel instead:
   implement `KernelBackend` + `registry()` / `ctx()` and add
   `impl FnKernel for MyFnKernel {}` — the `execute_cell` flow comes free.
4. **The provisioner** — `FnKernelProvisioner::new(registry, ctx)` serves the
   `fn` kernelspec; `register_on(&router_provisioner, registry, ctx)` also plugs
   the spec into a `MdUriRouterKernelProvisioner` so the `dynrt` router routes
   `dynrt://fn-kernel/**` cells here (the spec's `uri_patterns` metadata seeds
   the router registry). Or compose everything with
   `compose_local_server(router_provisioner)`.
5. **Drive it** — from a client: `DefaultJupyterClient::new(LocalTransport::new(server), session, user)`,
   `client.open_session("demo.ipynb", None).await` boots the `dynrt` router (or bind
   `fn` directly), and `client.execute(kernel_id, code, cell_id, session_id).await`
   runs the cell's `dynrt://fn-kernel/*` directives. The full executed flow is
   the example in [`src/adapters/kernel/mod.rs`](#srcadapterskernelmodrs).

Complete minimal example (executed): see the `register_on` example under
[`src/adapters/kernel/mod.rs`](#srcadapterskernelmodrs) — it registers `add`,
plugs the `fn` spec into the router provisioner, opens a session, and executes
one invoke cell end to end, asserting the `42` result.
