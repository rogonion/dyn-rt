# dyn-rt-reference-router-kernel

The reference router kernel (ADR 0018/0019): a jupyter kernel that resolves a
**reference** from a routed code cell and, for `op = "run"`, re-routes the
referenced code/cell to its kernel through the server. The router reads ONLY the
`dynrt.reference-router-kernel.lookup` snippet (router-level fields
`reference_db_type` — optional when the kernel has a default db — and `op`);
the ENTIRE raw cell markdown is then handed to the selected
`ReferenceProvider`, which recognizes its own directive tags in it (e.g. the
jsonpath provider's `dynrt.jsonpath-reference-provider.lookup`). Provider tags
are namespaced under the provider's own name, not under
`reference-router-kernel.lookup.*`.

> Note: like rust-fn-kernel, this crate still builds on the quarantined
> `dyn-rt-md-directive-old` / `dyn-rt-md-router-kernel-old`; migration to the
> URI-based md-uri-router-kernel is a later task.

Features:

- the **`ReferenceProvider` port**: `db_type()` + `find(code) -> Option<Reference>` — one searchable reference database per implementation (jsonpath first, kafka/SQL/… later); `find` receives the entire raw cell markdown
- **`ReferenceRegistry`**: `db_type -> Arc<dyn ReferenceProvider>`, shareable across kernel instances
- **`Reference`** model: wire-safe (strings only) — either inline `code`, or `notebook` + `cell_id` (resolved through the server's contents service), plus the target `kernel` and free-form `props`
- **`ReferenceRouterKernel`** implementing `KernelBackend`: `op = "resolve"` (default) returns the reference as an `execute_result`; `op = "run"` builds a run request and routes it via the `KernelRouter` port
- `ReferenceRouterProvisioner` adapter under the `reference-router` kernelspec, with an optional default db

Use cases:

- key → cell/code lookup: feed a reference key, get back the exact code or notebook+cell to execute
- the schema layer builds on the jsonpath reference provider for path-keyed validators/converters
- any searchable reference database plugged in as a provider, selected per cell by `reference_db_type`

## Contents

- **domain**
  - [`src/domain/kernel.rs`](#srcdomainkernelrs) — `LOOKUP_KEY`, op consts, `Reference`, `LookupSpec`, `ReferenceProvider` port
- **adapters**
  - [`src/adapters/kernel.rs`](#srcadapterskernelrs) — `ReferenceRouterProvisioner`, `REFERENCE_ROUTER_SPEC_NAME`, `register_on`
- **application**
  - [`src/application/kernel/registry.rs`](#srcapplicationkernelregistryrs) — `ReferenceRegistry`
  - [`src/application/kernel/invoke.rs`](#srcapplicationkernelinvokeurs) — `LookupRequest`, `parse_lookup`, `parse_snippet`
  - [`src/application/kernel/reference_router_kernel.rs`](#srcapplicationkernelreference_router_kernelrs) — `ReferenceRouterKernel`
- [`src/error.rs`](#srcerrorrs) — `ReferenceRouterError` (variant brief + example)

## `src/domain/kernel.rs`

The lookup model and the provider port.

### `LOOKUP_KEY`, `OP_RESOLVE`, `OP_RUN`

- represent: the lookup snippet key `reference-router-kernel.lookup` (fenced as ` ```toml dynrt.reference-router-kernel.lookup `) — the only directive the router reads — and the two ops: `resolve` (default, return the reference) and `run` (re-route the referenced code/cell)

### `Reference`

- represents: a resolved reference, wire-safe (strings only) — `kernel` (target kernelspec), form A `code` (inline), form B `notebook` + `cell_id`, plus free-form `props: EntityMap`
- method: `to_map() -> EntityMap` (renders the reference for `execute_result` / tests)

### `LookupSpec`

- represents: the parsed router-level lookup fields — `db_type: Option<String>` and `op: String`

### `ReferenceProvider` (port)

- represents: one searchable reference database, selected by `reference_db_type`
- methods: `db_type() -> &str`, `find(code: &str) -> Result<Option<Reference>, ReferenceRouterError>` — receives the ENTIRE RAW cell markdown; the provider recognizes its own tags and parses its own grammar

#### example(s)

```rust
use dyn_rt_reference_router_kernel::domain::kernel::{
    LOOKUP_KEY, OP_RESOLVE, OP_RUN, Reference, ReferenceProvider,
};
use dyn_rt_reference_router_kernel::error::ReferenceRouterError;

assert_eq!(LOOKUP_KEY, "reference-router-kernel.lookup");
assert_eq!(OP_RESOLVE, "resolve");
assert_eq!(OP_RUN, "run");

// a resolved reference renders as a map for execute_result
let reference = Reference {
    kernel: Some("rust-fn".to_string()),
    code: Some("fn_name = \"add\"".to_string()),
    ..Default::default()
};
let map = reference.to_map();
assert_eq!(map.get_str("kernel"), Some("rust-fn"));
assert!(map.get_str("code").is_some());

// a provider is any searchable db keyed by db_type
struct StaticProvider;
impl ReferenceProvider for StaticProvider {
    fn db_type(&self) -> &str {
        "static"
    }
    fn find(&self, _code: &str) -> Result<Option<Reference>, ReferenceRouterError> {
        Ok(Some(Reference {
            kernel: Some("echo".to_string()),
            code: Some("hello".to_string()),
            ..Default::default()
        }))
    }
}
assert_eq!(StaticProvider.db_type(), "static");
```

## `src/adapters/kernel.rs`

The jupyter-server adapter: a `KernelProvisioner` launching
`ReferenceRouterKernel`s under the `reference-router` kernelspec.

### `REFERENCE_ROUTER_SPEC_NAME`

- represents: the kernelspec name the reference router answers to (`"reference-router"`)

### `ReferenceRouterProvisioner`

- represents: `new(registry: Arc<ReferenceRegistry>, default_db: Option<String>)`; `registry() -> Arc<ReferenceRegistry>`; `set_server(&InProcessServer)` wires the server (kernel manager as router + contents service) after composition; `spec() -> KernelSpec` (metadata: `tags = ["lookup", "path"]`, `capabilities = ["resolve", "run"]`)

### `register_on`

- represents: registers the `reference-router` spec on an md-router-kernel provisioner, so the `dynrt` router can route to it and sessions can bind it directly

#### example(s)

```rust
use std::sync::Arc;

use dyn_rt_jupyter_server::domain::server::KernelProvisioner;
use dyn_rt_reference_router_kernel::adapters::kernel::{
    REFERENCE_ROUTER_SPEC_NAME, ReferenceRouterProvisioner,
};
use dyn_rt_reference_router_kernel::application::kernel::ReferenceRegistry;
use dyn_rt_reference_router_kernel::domain::kernel::{Reference, ReferenceProvider};
use dyn_rt_reference_router_kernel::error::ReferenceRouterError;

struct StaticProvider;
impl ReferenceProvider for StaticProvider {
    fn db_type(&self) -> &str { "static" }
    fn find(&self, _code: &str) -> Result<Option<Reference>, ReferenceRouterError> {
        Ok(None)
    }
}

let registry = Arc::new(ReferenceRegistry::new());
registry.register_provider(Arc::new(StaticProvider));

// default db configured -> lookup snippets may omit reference_db_type
let provisioner = ReferenceRouterProvisioner::new(registry.clone(), Some("static".to_string()));
assert_eq!(provisioner.registry().db_types(), vec!["static".to_string()]);

let spec = ReferenceRouterProvisioner::spec();
assert_eq!(spec.name, REFERENCE_ROUTER_SPEC_NAME);
assert_eq!(provisioner.list_specs().unwrap()[0].name, "reference-router");
```

## `src/application/kernel/registry.rs`

The standalone reference registry: `db_type -> Arc<dyn ReferenceProvider>`,
shareable across kernel instances.

### `ReferenceRegistry`

- methods: `new`, `register_provider(Arc<dyn ReferenceProvider>)` (keyed by the provider's `db_type()`, replacing any existing), `provider(db_type) -> Option<Arc<dyn ReferenceProvider>>`, `db_types() -> Vec<String>` (sorted), `resolve(db_type, code)` — looks up the provider (`UnknownDbType` with the known list when missing) and calls `find(code)`

#### example(s)

```rust
use std::sync::Arc;

use dyn_rt_reference_router_kernel::application::kernel::ReferenceRegistry;
use dyn_rt_reference_router_kernel::domain::kernel::{Reference, ReferenceProvider};
use dyn_rt_reference_router_kernel::error::ReferenceRouterError;

struct JsonpathLike;
impl ReferenceProvider for JsonpathLike {
    fn db_type(&self) -> &str { "jsonpath" }
    fn find(&self, code: &str) -> Result<Option<Reference>, ReferenceRouterError> {
        if code.contains("$.refs.add") {
            Ok(Some(Reference {
                kernel: Some("rust-fn".to_string()),
                code: Some("fn_name = \"add\"".to_string()),
                ..Default::default()
            }))
        } else {
            Ok(None)
        }
    }
}

let registry = ReferenceRegistry::new();
registry.register_provider(Arc::new(JsonpathLike));
assert_eq!(registry.db_types(), vec!["jsonpath".to_string()]);
assert!(registry.provider("jsonpath").is_some());
assert!(registry.provider("kafka").is_none());

// resolve hands the ENTIRE raw cell markdown to the provider
let found = registry
    .resolve("jsonpath", "lookup key = $.refs.add")
    .unwrap()
    .unwrap();
assert_eq!(found.kernel.as_deref(), Some("rust-fn"));
assert!(found.code.is_some());

// unknown db type -> UnknownDbType with the registered list
let err = registry.resolve("kafka", "anything").unwrap_err();
assert!(matches!(
    err,
    ReferenceRouterError::UnknownDbType { ref db_type, .. } if db_type == "kafka"
));
```

## `src/application/kernel/invoke.rs`

Lookup parsing: the router reads only the lookup snippet's router-level fields;
the whole raw cell goes to the provider untouched.

### `LookupRequest`

- represents: a parsed lookup — the resolved `db_type`, the `op`, and the ENTIRE raw cell `code` (passed to the provider as-is)

### `parse_lookup`

- represents: `parse_lookup(parser, code, default_db)` — extracts the `dynrt.reference-router-kernel.lookup` snippet, parses its payload (toml primary, json/yaml secondary) into a `LookupSpec`, validates `op` (`resolve`|`run`), and resolves `db_type` (explicit field, else `default_db`, else `NoDefaultDb`)

### `parse_snippet`

- represents: parsing any snippet payload as its declared format into a reflect tree via reflect's deser helpers (features `toml`/`yaml`/`json`)

#### example(s)

```rust
use dyn_rt_comrak_markdown::adapters::comrak::ComrakParser;
use dyn_rt_reference_router_kernel::application::kernel::parse_lookup;
use dyn_rt_reference_router_kernel::error::ReferenceRouterError;

const F: &str = "\u{60}\u{60}\u{60}"; // three backticks, escaped so this doc's fences stay intact
let parser = ComrakParser::new();

// explicit db type + op
let code = format!(
    "{F}toml dynrt.reference-router-kernel.lookup\nreference_db_type = \"jsonpath\"\nop = \"run\"\n{F}\n"
);
let req = parse_lookup(&parser, &code, None).unwrap();
assert_eq!(req.db_type, "jsonpath");
assert_eq!(req.op, "run");
assert_eq!(req.code, code); // the raw cell is handed through untouched

// no reference_db_type -> the kernel's default db; op defaults to resolve
let minimal = format!("{F}toml dynrt.reference-router-kernel.lookup\n{F}\n");
let req = parse_lookup(&parser, &minimal, Some("jsonpath")).unwrap();
assert_eq!(req.db_type, "jsonpath");
assert_eq!(req.op, "resolve");

// neither field nor default -> NoDefaultDb
let outcome = parse_lookup(&parser, &minimal, None);
assert!(matches!(outcome, Err(ReferenceRouterError::NoDefaultDb)));

// invalid op -> LookupParse
let bad = format!("{F}toml dynrt.reference-router-kernel.lookup\nop = \"explode\"\n{F}\n");
let outcome = parse_lookup(&parser, &bad, Some("jsonpath"));
assert!(matches!(outcome, Err(ReferenceRouterError::LookupParse { .. })));
```

## `src/application/kernel/reference_router_kernel.rs`

The router kernel itself: a `KernelBackend` over a shared registry + router +
optional contents service.

### `ReferenceRouterKernel`

- represents: `new(registry: Arc<ReferenceRegistry>, router: Arc<dyn KernelRouter>, contents: Option<Arc<dyn ContentsService>>, default_db: Option<String>)`
- methods: `registry()`, `execution_count()`, `interrupted()`, `shutdowns()`
- `execute_request` behavior: parse the lookup → resolve the reference through the provider (`UnknownReference` when nothing matches) → `op = "run"`: build the run request (inline code, or the referenced notebook cell's source via the contents service) and route it to `reference.kernel`; `op = "resolve"`: return the reference as an `execute_result` broadcast + `execute_reply`

#### example(s)

```rust
use std::sync::{Arc, Mutex};

use dyn_rt_jupyter_protocol::application::{execute_request, parse_execute_request, reply_envelope};
use dyn_rt_jupyter_protocol::domain::{Channel, Message, msg};
use dyn_rt_jupyter_server::domain::server::{ExecutionContext, KernelBackend, KernelReply};
use dyn_rt_jupyter_server::error::ServerError;
use dyn_rt_md_router_kernel_old::domain::kernel::KernelRouter;
use dyn_rt_reference_router_kernel::application::kernel::{
    ReferenceRegistry, ReferenceRouterKernel,
};
use dyn_rt_reference_router_kernel::domain::kernel::{Reference, ReferenceProvider};
use dyn_rt_reference_router_kernel::error::ReferenceRouterError;
use dyn_rt_reflect::{EntityMap, Reflect, box_reflect, entity_map};

struct StaticProvider;
impl ReferenceProvider for StaticProvider {
    fn db_type(&self) -> &str { "static" }
    fn find(&self, _code: &str) -> Result<Option<Reference>, ReferenceRouterError> {
        Ok(Some(Reference {
            kernel: Some("echo".to_string()),
            code: Some("hello from the reference".to_string()),
            ..Default::default()
        }))
    }
}

struct RecordingRouter {
    seen: Mutex<Vec<(String, String)>>, // (kernel, code)
}
impl KernelRouter for RecordingRouter {
    fn list_specs(&self) -> Result<Vec<dyn_rt_jupyter_server::domain::server::KernelSpec>, ServerError> {
        Ok(Vec::new())
    }
    fn route(&self, kernel_name: &str, message: Message, _ctx: &ExecutionContext) -> Result<KernelReply, ServerError> {
        let content = message
            .envelope
            .content
            .reflect_as_any()
            .downcast_ref::<EntityMap>()
            .unwrap();
        let exec = parse_execute_request(content).unwrap();
        self.seen
            .lock()
            .unwrap()
            .push((kernel_name.to_string(), exec.code.clone()));
        Ok(KernelReply {
            reply: Some(Message {
                envelope: reply_envelope(
                    &message.envelope,
                    msg::EXECUTE_REPLY,
                    box_reflect(entity_map! { "status" => "ok".to_string() }),
                ),
                channel: Channel::Shell,
            }),
            broadcasts: Vec::new(),
        })
    }
}

let registry = Arc::new(ReferenceRegistry::new());
registry.register_provider(Arc::new(StaticProvider));
let router = Arc::new(RecordingRouter { seen: Mutex::new(Vec::new()) });

// default db "static": the lookup snippet may omit reference_db_type
let mut kernel = ReferenceRouterKernel::new(registry, router.clone(), None, Some("static".to_string()));

const F: &str = "\u{60}\u{60}\u{60}"; // three backticks, escaped so this doc's fences stay intact
let code = format!(
    "{F}toml dynrt.reference-router-kernel.lookup\nop = \"run\"\n{F}\n"
);
let req = execute_request(&code, "cell-1", "s1", "tester");
let reply = kernel.handle(&req, &ExecutionContext::default()).unwrap();
assert_eq!(reply.reply.unwrap().envelope.header.msg_type, msg::EXECUTE_REPLY);
assert_eq!(kernel.execution_count(), 1);

// op=run re-routed the REFERENCED code to the reference's kernel
let seen = router.seen.lock().unwrap();
assert_eq!(seen[0].0, "echo");
assert_eq!(seen[0].1, "hello from the reference");
drop(seen);

// op=resolve (default) returns the reference itself as an execute_result
let resolve_code = format!("{F}toml dynrt.reference-router-kernel.lookup\n{F}\n");
let reply = kernel
    .handle(
        &execute_request(&resolve_code, "cell-2", "s1", "tester"),
        &ExecutionContext::default(),
    )
    .unwrap();
assert!(reply
    .broadcasts
    .iter()
    .any(|m| m.envelope.header.msg_type == msg::EXECUTE_RESULT));
```

## `src/error.rs`

One closed error enum for the module (ADR 0002).

### `ReferenceRouterError`

- `Markdown { message }` — the code-cell markdown failed to parse
- `LookupParse { message }` — the lookup snippet could not be parsed, or `op` is not `resolve`/`run`
- `NoDefaultDb` — no `reference_db_type` in the lookup AND no default db configured on the kernel
- `UnknownDbType { db_type, known }` — the named provider is not in the registry (carries the registered db types)
- `UnknownReference { key }` — the provider found no reference matching the lookup
- `ResolveFailed { message }` — the reference could not become an execution (missing code / notebook+cell_id, no kernel, no contents service wired)
- `Adapter(Box<dyn std::error::Error>)` — an underlying adapter failed; chained via `Error::source()`

#### example(s)

```rust
use dyn_rt_reference_router_kernel::error::ReferenceRouterError;

let err = ReferenceRouterError::NoDefaultDb;
assert_eq!(
    err.to_string(),
    "no reference_db_type in lookup and no default db configured"
);

let err = ReferenceRouterError::UnknownDbType {
    db_type: "kafka".to_string(),
    known: vec!["jsonpath".to_string()],
};
assert_eq!(
    err.to_string(),
    "unknown reference_db_type 'kafka' (registered: [\"jsonpath\"])"
);

let err = ReferenceRouterError::UnknownReference {
    key: "$.refs.nope".to_string(),
};
assert_eq!(err.to_string(), "no reference matches key '$.refs.nope'");
```
