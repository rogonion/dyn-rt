# dyn-rt-manipulation-kernel

Manipulation actions **on top of the fn-kernel** (ADR 0022/0024) — this module
is NOT a `KernelBackend` of its own. It registers the `manipulation.*`
functions into the fn-kernel's shared `FnRegistry`, so a notebook cell is an
ordinary `dynrt://fn-kernel/invoke` directive routed by the
md-uri-router-kernel to the fn-kernel like any other fn. get / set / delete at
a JSONPath run over a **current document** held in the fn-kernel's session
`FnContext` under the `manipulation.doc` key.

Features:

- six registered fns: `manipulation.get` / `manipulation.set` / `manipulation.delete` (JSONPath ops returning match array / counts) and `manipulation.doc.get` / `manipulation.doc.set` / `manipulation.doc.reset` (the current document)
- the current document lives in the shared `FnContext` (`manipulation.doc` key, default empty object) — one store, two surfaces: the fns and the `dynrt://fn-kernel/ctx/*` directives see the same state
- `set`'s `value` argument is resolved by the fn-kernel before the fn runs: `type = "value"` literals are normalized to native reflect values; `type = "invocation"` calls another registered fn — that is how native Rust types (structs, ctx-stashed values) reach the document
- `set` applies values as-is (no conversion — a structural mismatch fails with the reflect `ReflectApply` error); setting a _missing_ key of a plain map fails ("no default for the value type") — set existing keys, or maps with typed values
- typed cell builders (`src/adapters/directives.rs`): `ManipCell` constructs/deconstructs these invoke cells without string concatenation (toml/json/yaml, feature-gated), including `doc_set_invocation` / `set_invocation` for `type = "invocation"` values (native values from registered fns — e.g. a program source fn)
- shared `.ipynb` fixtures in `libs/testdata/manipulation-kernel/` (plain fn-kernel invoke cells — shared verbatim with other languages' ports); the dyn-rt-stack registers the fns on its default fn registry automatically

Use cases:

- the get/set/delete building blocks for program-level walk loops (each step is a key-router lookup resolving to a manipulation or fn invoke cell, executed through the jupyter client/server pathway)
- notebook-driven data shaping: `doc/set` the data, `get`/`set`/`delete` at paths, `doc/get` the result

## What it means to be the manipulation-kernel

There is no new port: the module composes two existing ones. The "what it means"
is the fn contract — `Fn(&EntityMap args, &FnContext ctx) -> Result<Box<dyn Reflect>, FnKernelError>`
— plus the ctx-doc convention:

```
cell (markdown) ──dynrt://fn-kernel/invoke──> md-uri-router-kernel (dynrt) ──> fn-kernel
                                                                        │
                                                        FnRegistry: manipulation.* fns
                                                                        │
                                                        FnContext ── "manipulation.doc" key
                                                                     = the current document
```

1. **Fn names** — `domain.rs` constants: `manipulation.get|set|delete`, `manipulation.doc.get|set|reset`, and `DOC_CTX_KEY`.
2. **Registration** — `application::register_manipulation(&dyn FnRegistry)` registers all six fns, implemented over `dyn-rt-manipulation` (`get_str`/`set_str`/`delete_str`).
3. **Typed cells** — `adapters::directives::ManipCell` builds the invoke cells in toml/json/yaml.

## Contents

- [What it means to be the manipulation-kernel](#what-it-means-to-be-the-manipulation-kernel)
- [dyn-rt-manipulation-kernel](#dyn-rt-manipulation-kernel)
  - [Contents](#contents)
  - [`src/domain.rs`](#srcdomainrs)
    - [fn-name constants, `DOC_CTX_KEY`, `current_doc`](#fn-name-constants-doc_ctx_key-current_doc)
  - [`src/application.rs`](#srcapplicationrs)
    - [`register_manipulation`](#register_manipulation)
      - [example(s)](#examples)
  - [`src/adapters/directives.rs`](#srcadaptersdirectivesrs)
    - [`ManipCell`, `manip_payload_of`, `is_manipulation_fn`](#manipcell-manip_payload_of-is_manipulation_fn)
      - [example(s)](#examples-1)
  - [The directive reference (invoke payloads)](#the-directive-reference-invoke-payloads)
  - [Setting up the manipulation fns, step by step](#setting-up-the-manipulation-fns-step-by-step)

## `src/domain.rs`

The constants and the current-doc helper — the whole "domain" of the module,
since the behavior lives in the registered fns, not in new types.

### fn-name constants, `DOC_CTX_KEY`, `current_doc`

- represents: `FN_GET`/`FN_SET`/`FN_DELETE`/`FN_DOC_GET`/`FN_DOC_SET`/`FN_DOC_RESET`,
  `ALL_MANIPULATION_FNS`, the `DOC_CTX_KEY` ctx key (`"manipulation.doc"`), and
  `current_doc(ctx)` (the ctx value, or an empty object when unset)

## `src/application.rs`

### `register_manipulation`

- represents: the application use case "install the manipulation actions on a
  registry" — registers the six fns over `dyn-rt-manipulation` + the ctx doc
- errors: `FnKernelError::ArgError` for a missing/non-string arg,
  `FnKernelError::FnFailed` wrapping the `ManipulationError` for path/apply failures

#### example(s)

```rust
use std::sync::Arc;
use dyn_rt_fn_kernel::adapters::registry::DefaultFnRegistry;
use dyn_rt_fn_kernel::domain::kernel::FnRegistry;
use dyn_rt_manipulation_kernel::register_manipulation;

let registry = DefaultFnRegistry::new();
register_manipulation(&registry);
assert_eq!(registry.len(), 6);
assert!(registry.contains("manipulation.set"));
```

## `src/adapters/directives.rs`

Typed builders — serde + serde_json are imported ONLY in this file
(ADR 0002/0003); the module is gated on the `toml`/`yaml`/`json` features.

### `ManipCell`, `manip_payload_of`, `is_manipulation_fn`

- represents: a code cell of `manipulation.*` invoke directives, built op by
  op: `get(path, fmt)`, `set(path, &value, fmt)`, `set_invocation(path, fn_name, args, fmt)`,
  `delete(path, fmt)`, `doc_get(fmt)`, `doc_set(&value, fmt)`, `doc_reset(fmt)`,
  `to_markdown()`; `manip_payload_of(&directive)` deconstructs back to the
  `InvokePayload`; `is_manipulation_fn(&registry, name)` checks registration

#### example(s)

```rust
use dyn_rt_manipulation_kernel::adapters::directives::ManipCell;

let cell = ManipCell::new()
    .doc_set(&serde_json::json!({"a": 1}), "toml")
    .unwrap()
    .set("$.a", &5i64, "toml")
    .unwrap()
    .doc_get("toml")
    .unwrap();
let md = cell.to_markdown();
assert!(md.contains("dynrt://fn-kernel/invoke"));
assert!(md.contains("manipulation.set"));
assert_eq!(cell.len(), 3);
```

End-to-end through the stack (the default stack already registers the fns):

```rust
use dyn_rt_jupyter_server::domain::server::{Content, ContentModel};
use dyn_rt_manipulation_kernel::adapters::directives::ManipCell;
use dyn_rt_stack::compose_default_stack;

let stack = compose_default_stack();
let client = stack.client();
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

let cell = ManipCell::new()
    .doc_set(&serde_json::json!({"a": 1, "b": {"c": 2}}), "toml")
    .unwrap()
    .doc_get("toml")
    .unwrap();
let outcome = client
    .execute(&session.kernel.id, &cell.to_markdown(), "cell-1", &session.id).await
    .unwrap();
assert_eq!(
    outcome
        .reply
        .envelope
        .content
        .reflect_as_any()
        .downcast_ref::<dyn_rt_reflect::EntityMap>()
        .and_then(|c| c.get_str("status")),
    Some("ok")
);
```

## The directive reference (invoke payloads)

All ops are `dynrt://fn-kernel/invoke` directives (toml/json/yaml body) with these
`fn_name` + `arguments`:

| `fn_name`                | arguments                       | result (`execute_result`)                          |
| ------------------------ | ------------------------------- | -------------------------------------------------- |
| `manipulation.get`       | `path` (string)                 | array of ALL matches at the path (`[]` = no match) |
| `manipulation.set`       | `path` (string), `value` (value | invocation)                                        | number of values set |
| `manipulation.delete`    | `path` (string)                 | number of values deleted                           |
| `manipulation.doc.get`   | —                               | the whole current document                         |
| `manipulation.doc.set`   | `value` (value                  | invocation)                                        | `1`                  |
| `manipulation.doc.reset` | —                               | `true` when a document was present                 |

```toml dynrt://fn-kernel/invoke
fn_name = "manipulation.set"

[arguments.path]
type = "value"
value = "$.a"

[arguments.value]
type = "invocation"   # native value from a registered fn; or type = "value" for a literal
fn_name = "answer"
```

## Setting up the manipulation fns, step by step

1. **Get a registry** — the stack's shared one (`stack.fn_registry()`), or your
   own `Arc<dyn FnRegistry>` passed to `DefaultFnKernel::new` / `register_fn_on`.
2. **Register** — `register_manipulation(registry.as_ref())` (the default stack
   does this for you).
3. **Build cells** — `ManipCell` typed builders, or write the invoke directives
   directly (see the reference above); fixtures in `libs/testdata/manipulation-kernel/`.
4. **Execute** — through the jupyter client (`client.execute(...).await` on a session
   bound to `dynrt` or `fn`), or in-process via `registry.call("manipulation.get", &args, &ctx)`.
