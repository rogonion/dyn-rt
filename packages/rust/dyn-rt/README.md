# dyn-rt (Rust)

The **dynamic runtime** for Rust: a dynamic layer over the language's own data
types — built-ins and user structs/enums alike — plus a Jupyter-protocol
runtime in which every kernel exchange is a standard `.ipynb` notebook cell
(ADR 0018). There is no built-in JSON value model; dynamic maps are
`EntityMap` from the `reflect` module.

This crate is the **facade**: one package, one cargo feature per module, so
dependents only compile what they use (ADR 0003/0007). Each feature re-exports
its module crate unchanged; the module crates live at `libs/rust/<module>/`
(data shape) and `libs/rust/runtime/<module>/` (Jupyter runtime).

```toml
[dependencies]
dyn-rt = { version = "2.0.0", features = ["stack"] }   # opt into the runtime
```

## Features (modules)

### Data shape (default features)

| Feature         | Module path            | What it provides                                                                                          |
| --------------- | ---------------------- | --------------------------------------------------------------------------------------------------------- |
| `reflect`       | `dyn_rt::reflect`      | Runtime reflection: `Reflect*` traits, `EntityMap`, `box_reflect`, kind routing, derive macros            |
| `jsonpath`      | `dyn_rt::jsonpath`     | JSONPath AST + parse pipeline over any reflected tree, `PathRegistry`/`LineageIndex` ports + adapters     |
| `manipulation`  | `dyn_rt::manipulation` | get / set / delete / for_each / are_equal at a JSONPath, `DynObject`                                      |
| `metadatamodel` | `dyn_rt::metadatamodel`| The metadata model as an `EntityMap` tree with subdomains (core, address, rows, groupindex, …)          |
| `uri`           | `dyn_rt::uri`          | RFC 3986 URI parse/render tree, percent-codec helpers, builder                                            |
| `uri-matcher`   | `dyn_rt::uri_matcher`   | URI pattern compile/match (wildcards) over parsed URIs                                                    |
| `markdown`      | `dyn_rt::markdown`     | Markdown (micromark + GFM via comrak) AST, parse/render, `ComrakParser` adapter                            |

### Jupyter runtime (opt-in, ADR 0018)

| Feature               | Module path                            | What it provides                                                              |
| --------------------- | -------------------------------------- | ----------------------------------------------------------------------------- |
| `jupyter-protocol`    | `dyn_rt::jupyter_protocol`             | nbformat v4 + wire-message domain/application                                  |
| `jupyter-server`      | `dyn_rt::jupyter_server`               | `Server` port + `DefaultJupyterServer` (in-process) adapter                     |
| `jupyter-client`      | `dyn_rt::jupyter_client`               | `Client` port + `DefaultJupyterClient` with `InProcessTransport`               |
| `md-directive`        | `dyn_rt::md_directive`                  | Markdown directives: code block + URI tag extraction, `Directives` collector  |
| `md-uri-router-kernel`| `dyn_rt::md_uri_router_kernel`         | Middleware kernel: URI-pattern routing of stamped cells, `UriKernelRegistry`    |
| `fn-kernel`           | `dyn_rt::fn_kernel`                    | Endpoint kernel executing a shareable `FnRegistry` (`DefaultFnRegistry`)        |
| `key-router-kernel`   | `dyn_rt::key_router_kernel`            | Endpoint kernel routing by lookup key (jsonpath, …) via `LookupRegistry`        |
| `manipulation-kernel` | `dyn_rt::manipulation_kernel`          | Registers get/set/delete fns into an `FnRegistry` (built on `fn-kernel`)       |
| `stack`               | `dyn_rt::stack`                        | `compose_default_stack()` / `StackBuilder`: server + client + all kernels wired |

`reflect-derive` is also available standalone for the proc macros alone.

## Example

```rust
use dyn_rt::jsonpath;
use dyn_rt::reflect::{Reflect, ReflectKind, kind_of};

let path = jsonpath::parse("$.store.book[0].title");
assert_eq!(path.to_string(), "$.store.book[0].title");

let value = 42i64;
let reflected: &dyn Reflect = &value;
assert_eq!(kind_of(reflected), ReflectKind::Scalar);
```

With the `stack` feature, the whole runtime is one call:

```rust
let stack = dyn_rt::stack::compose_default_stack();
let server = stack.server();   // Arc<dyn Server>
let client = stack.client();   // Arc<dyn Client>
```

(compile with `--features stack`; see `tests/smoke.rs` for one usage per feature.)

## Module crates

The facade re-exports the module crates directly — depend on
`dyn-rt-<module>` (e.g. `dyn-rt-jsonpath`) if you want a single module without
the facade. `dyn-rt-test-support` (dev-only test harness) is intentionally
not re-exported.
