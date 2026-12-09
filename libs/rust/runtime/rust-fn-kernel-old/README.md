# dyn-rt-rust-fn-kernel-old (quarantined predecessor of `dyn-rt-rust-fn-kernel`)

> Quarantined: this is the dot-tag generation (`dynrt.rust-fn-kernel.invoke`), built on
> `dyn-rt-md-directive-old` / `dyn-rt-md-router-kernel-old`. The fresh `rust-fn-kernel`
> crate is rewritten from scratch on the URI-directive model (md-uri-router-kernel).

The rust-fn kernel (ADR 0018/0019): a jupyter kernel that executes **registered
Rust functions** in response to a routed code cell. A cell carries a fenced
block tagged `toml dynrt.rust-fn-kernel.invoke` whose payload names the function
and its arguments (toml primary, json/yaml secondary); the wire format is text
by necessity, but once parsed, arguments and results are native reflect values
(`Box<dyn Reflect>`) — in-process callers get the real typed value.

> Note: this crate still builds on the quarantined `dyn-rt-md-directive-old` /
> `dyn-rt-md-router-kernel-old` (dot-tag directives `dynrt.<key>`); migration to
> the URI-based `dyn-rt-md-directive` / `dyn-rt-md-uri-router-kernel` is a later
> task. The `KernelBackend`/`KernelProvisioner` ports it implements are the
> current jupyter-server ones.

Features:

- a standalone, shareable **`FnRegistry`**: `name -> Fn(&EntityMap) -> Result<Box<dyn Reflect>>`, `Arc`-shareable across any number of kernel instances; manageable in-program via `register` / `remove` / `merge`
- **`RustFnKernel`** implementing the server's `KernelBackend` port: `execute_request` → parse invoke snippet → resolve arguments → call → `execute_result` broadcast (or in-band `error` broadcast); also `shutdown`/`interrupt`
- argument resolution with two types: `value` (a literal carried in the snippet) and `invocation` (produce the native value by calling another registered fn, recursively)
- `RustFnProvisioner` adapter: launches kernels under the `rust-fn` kernelspec, all sharing one registry; `register_on` helper to add the spec to an md-router-kernel provisioner

Use cases:

- exposing in-program Rust functions to notebook cells (fn invocation as a kernel)
- value conversion for other kernels: an `invocation` argument can call a fn that returns a native (indirection) value stored in the program
- tests and in-process execution where the caller wants the real native result, not a string

## Contents

- **domain**
  - [`src/domain/kernel.rs`](#srcdomainkernelrs) — `INVOKE_KEY`, arg-type consts, `InvokeSpec`
- **adapters**
  - [`src/adapters/kernel.rs`](#srcadapterskernelrs) — `RustFnProvisioner`, `RUST_FN_SPEC_NAME`, `register_on`
- **application**
  - [`src/application/kernel/registry.rs`](#srcapplicationkernelregistryrs) — `FnRegistry`, `RegisteredFn`
  - [`src/application/kernel/invoke.rs`](#srcapplicationkernelinvokeurs) — `find_invoke`, `parse_invoke_code`, `parse_invoke`, `parse_snippet`, `resolve_arguments`, `resolve_invoke`, `to_native`, `string_array`
  - [`src/application/kernel/rust_fn_kernel.rs`](#srcapplicationkernelrust_fn_kernelrs) — `RustFnKernel`
- [`src/error.rs`](#srcerrorrs) — `RustFnError` (variant brief + example)

## `src/domain/kernel.rs`

The invoke model: the directive key of the invoke snippet and the argument-type
consts.

### `INVOKE_KEY`, `ARG_TYPE_VALUE`, `ARG_TYPE_INVOCATION`

- represent: the instruction directive key `rust-fn-kernel.invoke` (fenced as ` ```toml dynrt.rust-fn-kernel.invoke `), and the two argument table types — `value` (literal in the snippet) and `invocation` (native value produced by calling another registered fn)

### `InvokeSpec`

- represents: a parsed invoke snippet — `fn_name: String` + the raw `arguments` table as a reflect tree (resolution happens in the application layer)

#### example(s)

```rust
use dyn_rt_rust_fn_kernel_old::domain::kernel::{ARG_TYPE_INVOCATION, ARG_TYPE_VALUE, INVOKE_KEY};

assert_eq!(INVOKE_KEY, "rust-fn-kernel.invoke");
assert_eq!(ARG_TYPE_VALUE, "value");
assert_eq!(ARG_TYPE_INVOCATION, "invocation");
```

## `src/adapters/kernel.rs`

The jupyter-server adapter: a `KernelProvisioner` launching `RustFnKernel`s
under the `rust-fn` kernelspec, all sharing one `Arc<FnRegistry>`.

### `RUST_FN_SPEC_NAME`

- represents: the kernelspec name the rust-fn kernel answers to (`"rust-fn"`)

### `RustFnProvisioner`

- represents: `new(registry: Arc<FnRegistry>)`; `registry() -> &Arc<FnRegistry>` (manage the shared registry even after launches — register/remove/merge); `spec() -> KernelSpec` (metadata declares `tags = ["fn", "local"]`, `capabilities = ["execute", "stream"]`)
- `launch` returns `UnknownKernel` for any other name

### `register_on`

- represents: registers the `rust-fn` spec on an md-router-kernel provisioner, so the `dynrt` router kernel can route to it AND sessions can bind `rust-fn` directly

#### example(s)

```rust
use std::sync::Arc;

use dyn_rt_jupyter_server::domain::server::{KernelProvisioner, KernelSpec};
use dyn_rt_rust_fn_kernel_old::adapters::kernel::{RUST_FN_SPEC_NAME, RustFnProvisioner};
use dyn_rt_rust_fn_kernel_old::application::kernel::FnRegistry;
use dyn_rt_reflect::{EntityMap, box_reflect};

let registry = Arc::new(FnRegistry::new());
let provisioner = RustFnProvisioner::new(registry.clone());

let spec: KernelSpec = RustFnProvisioner::spec();
assert_eq!(spec.name, RUST_FN_SPEC_NAME);
assert_eq!(provisioner.list_specs().unwrap().len(), 1);

// the registry is shared: manage it through the provisioner even after launch
provisioner.registry().register("answer", |_args: &EntityMap| {
    Ok(box_reflect(42i64))
});
assert!(registry.contains("answer"));

let backend = provisioner.launch("rust-fn", None).unwrap();
drop(backend);
assert!(provisioner.launch("other", None).is_err());
```

## `src/application/kernel/registry.rs`

The standalone function registry — an independent object, not tied to any
kernel. The kernel only reads (`call` / `names`) at execution time.

### `RegisteredFn`

- represents: `Arc<dyn Fn(&EntityMap) -> Result<Box<dyn Reflect>, RustFnError>>` — takes the resolved arguments (arg name → native reflect value), returns a native reflect value

### `FnRegistry`

- represents: `name -> RegisteredFn` in a `Mutex<HashMap>` (interior mutability, so registration works through a shared `Arc`)
- methods: `new`, `register(name, f) -> bool` (true when replacing), `remove(name) -> bool`, `merge(&other) -> usize` (other wins on clashes), `call(name, args)`, `contains`, `names`, `len`, `is_empty`
- `call` wraps non-`FnFailed` errors from the fn into `FnFailed { name, .. }`; unknown names raise `UnknownFn`

#### example(s)

```rust
use dyn_rt_reflect::{EntityMap, Reflect, box_reflect, entity_map};
use dyn_rt_rust_fn_kernel_old::application::kernel::FnRegistry;
use dyn_rt_rust_fn_kernel_old::error::RustFnError;

fn get_i64(args: &EntityMap, key: &str) -> i64 {
    args.get(key).and_then(|v| v.reflect_scalar_i64()).unwrap_or(0)
}

let registry = FnRegistry::new();
registry.register("add", |args: &EntityMap| {
    Ok(box_reflect(get_i64(args, "a") + get_i64(args, "b")))
});
registry.register("double", |args: &EntityMap| {
    Ok(box_reflect(get_i64(args, "x") * 2))
});

assert!(registry.contains("add"));
let mut names = registry.names();
names.sort();
assert_eq!(names, vec!["add".to_string(), "double".to_string()]);
assert_eq!(registry.len(), 2);

// call with native args -> native result
let args = entity_map! { "a" => box_reflect(2i64), "b" => box_reflect(3i64) };
let result = registry.call("add", &args).unwrap();
assert_eq!(result.reflect_scalar_i64(), Some(5));

// remove + merge
assert!(registry.remove("double"));
assert!(!registry.contains("double"));
let other = FnRegistry::new();
other.register("mul", |args: &EntityMap| {
    Ok(box_reflect(get_i64(args, "a") * get_i64(args, "b")))
});
assert_eq!(registry.merge(&other), 1);
assert!(registry.contains("mul"));

// unknown fn -> UnknownFn
let outcome = registry.call("nope", &EntityMap::new());
assert!(matches!(outcome, Err(RustFnError::UnknownFn { .. })));
```

## `src/application/kernel/invoke.rs`

Invoke-snippet parsing and argument resolution: the `dynrt.rust-fn-kernel.invoke`
fenced block's payload (toml primary, json/yaml secondary) is parsed via
reflect's deser helpers into a native tree; arguments resolve recursively.

### `find_invoke`

- represents: finding the invoke instruction among a cell's extracted directives (old dot-tag `Directive` shape, `key.domain == INVOKE_KEY`)

### `parse_invoke_code` / `parse_invoke` / `parse_snippet`

- represent: extract + parse a whole cell's invoke snippet (`parse_invoke_code(parser, code)`), parse a payload into an `InvokeSpec` (`parse_invoke(format, payload)` — requires string `fn_name`; `arguments` optional), and parse any payload into a reflect tree (`parse_snippet(format, payload)` via reflect's deser helpers, features `toml`/`yaml`/`json`)

### `resolve_arguments` / `resolve_invoke`

- represent: resolving the `arguments` table into concrete native values — `value` clones the literal subtree (normalized via `to_native`), `invocation` recursively resolves nested `arguments` and calls the registered `fn_name`; `resolve_invoke(spec, registry) -> (fn_name, args)` is the full execution input

### `to_native` / `string_array`

- represent: normalizing a parsed snippet tree (e.g. `serde_json::Value`) into native reflect values — scalars become `String`/`i64`/`f64`/`bool` (numeric/bool checked BEFORE string, which would stringify them), sequences become `Vec<Box<dyn Reflect>>`, maps become `EntityMap` — so fns can downcast; and a helper reading a string-array field from a reflect map

#### example(s)

```rust
use dyn_rt_reflect::{as_map, box_reflect};
use dyn_rt_rust_fn_kernel_old::application::kernel::{
    FnRegistry, parse_invoke, parse_snippet, resolve_invoke, to_native,
};

// the invoke payload: a value arg + an invocation arg (native value from a fn)
let payload = r#"
fn_name = "add"

[arguments.a]
type = "value"
value = 2

[arguments.b]
type = "invocation"
fn_name = "double"

[arguments.b.arguments.x]
type = "value"
value = 21
"#;
let spec = parse_invoke("toml", payload).unwrap();
assert_eq!(spec.fn_name, "add");

let registry = FnRegistry::new();
registry.register("double", |args: &dyn_rt_reflect::EntityMap| {
    let x = args.get("x").and_then(|v| v.reflect_scalar_i64()).unwrap_or(0);
    Ok(box_reflect(x * 2))
});

// resolve: a = 2 (literal), b = double(21) = 42 (invocation)
let (name, args) = resolve_invoke(&spec, &registry).unwrap();
assert_eq!(name, "add");
assert_eq!(args.get("a").and_then(|v| v.reflect_scalar_i64()), Some(2));
assert_eq!(args.get("b").and_then(|v| v.reflect_scalar_i64()), Some(42));

// to_native: snippet trees come back as native types (i64, not stringified)
let tree = parse_snippet("toml", "x = 1\n").unwrap();
let native = to_native(&*tree);
let map = as_map(&*native).unwrap();
let x = map
    .reflect_get(&box_reflect("x".to_string()))
    .unwrap();
assert_eq!(x.reflect_scalar_i64(), Some(1));
```

## `src/application/kernel/rust_fn_kernel.rs`

The kernel itself: a `KernelBackend` over a shared `Arc<FnRegistry>`.

### `RustFnKernel`

- represents: `new(registry: Option<Arc<FnRegistry>>)` — pass `None` to get an internal registry (manage it via `registry()`), or share one across instances
- methods: `registry()`, `invoke(fn_name, args)` (direct in-process call returning the native value), `execution_count()`, `interrupted()`, `shutdowns()`
- `handle` behavior: `execute_request` → parse/resolve/call → `execute_result` iopub broadcast with `text/plain` data (or in-band `error` broadcast) + `execute_reply` (`status` ok/error); `shutdown_request` / `interrupt_request` answered per protocol; anything else is `InvalidRequest`

#### example(s)

```rust
use dyn_rt_jupyter_protocol::application::execute_request;
use dyn_rt_jupyter_protocol::domain::msg;
use dyn_rt_jupyter_server::domain::server::{ExecutionContext, KernelBackend};
use dyn_rt_reflect::{EntityMap, Reflect, box_reflect, entity_map};
use dyn_rt_rust_fn_kernel_old::application::kernel::RustFnKernel;

// None -> the kernel owns an internal registry; manage it through registry()
let mut kernel = RustFnKernel::new(None);
kernel.registry().register("add", |args: &EntityMap| {
    let a = args.get("a").and_then(|v| v.reflect_scalar_i64()).unwrap_or(0);
    let b = args.get("b").and_then(|v| v.reflect_scalar_i64()).unwrap_or(0);
    Ok(box_reflect(a + b))
});

// direct in-process call returns the real native value
let args = entity_map! { "a" => box_reflect(20i64), "b" => box_reflect(22i64) };
let result = kernel.invoke("add", &args).unwrap();
assert_eq!(result.reflect_scalar_i64(), Some(42));

// over the wire: a cell carrying the invoke snippet executes the fn
const F: &str = "\u{60}\u{60}\u{60}"; // three backticks, escaped so this doc's fences stay intact
let code = format!(
    "{F}toml dynrt.rust-fn-kernel.invoke\nfn_name = \"add\"\n\n[arguments.a]\ntype = \"value\"\nvalue = 20\n\n[arguments.b]\ntype = \"value\"\nvalue = 22\n{F}\n"
);
let req = execute_request(&code, "cell-1", "s1", "tester");
let reply = kernel.handle(&req, &ExecutionContext::default()).unwrap();
assert_eq!(reply.reply.unwrap().envelope.header.msg_type, msg::EXECUTE_REPLY);
assert_eq!(kernel.execution_count(), 1);
// the result went out as an execute_result broadcast
assert!(reply
    .broadcasts
    .iter()
    .any(|m| m.envelope.header.msg_type == msg::EXECUTE_RESULT));

// unknown fn in the snippet -> in-band error broadcast + error status
let bad = format!("{F}toml dynrt.rust-fn-kernel.invoke\nfn_name = \"nope\"\n{F}\n");
let reply = kernel
    .handle(&execute_request(&bad, "cell-2", "s1", "tester"), &ExecutionContext::default())
    .unwrap();
assert!(reply
    .broadcasts
    .iter()
    .any(|m| m.envelope.header.msg_type == msg::ERROR));
```

## `src/error.rs`

One closed error enum for the module (ADR 0002).

### `RustFnError`

- `Markdown { message }` — the code-cell markdown failed to parse
- `InvokeParse { message }` — the `dynrt.rust-fn-kernel.invoke` snippet could not be parsed as its declared format, or lacks `fn_name` / a well-shaped `arguments` table
- `UnknownFn { name }` — no function registered under this name
- `ArgError { message }` — an argument could not be resolved (unknown `type`, missing field, bad nested invocation)
- `FnFailed { name, message }` — a registered function returned an error (also wraps non-`FnFailed` fn errors at `call` time)
- `Adapter(Box<dyn std::error::Error>)` — an underlying adapter failed; chained via `Error::source()`

#### example(s)

```rust
use dyn_rt_rust_fn_kernel_old::error::RustFnError;

let err = RustFnError::UnknownFn {
    name: "nope".to_string(),
};
assert_eq!(err.to_string(), "unknown fn: nope");

let err = RustFnError::ArgError {
    message: "argument 'a' has unknown type 'magic' (expected value|invocation)".to_string(),
};
assert!(err.to_string().contains("argument error"));

let err = RustFnError::FnFailed {
    name: "add".to_string(),
    message: "boom".to_string(),
};
assert_eq!(err.to_string(), "fn 'add' failed: boom");
```
