# Examples — `jupyter-notebook-runtime` (Rust): the composed server pipeline and the absorbed execution core

Module crate: `dyn-rt-jupyter-notebook-runtime` (`libs/rust/jupyter-notebook-runtime`, ADR 0017/0018), also in the `dyn-rt` facade as feature `jupyter-notebook-runtime` (`dyn_rt::jupyter_notebook_runtime`; `jupyter-notebook-runtime-fn` adds the fn kernel backend, `jupyter-notebook-runtime-file-store` the `.ipynb` locator + schema validation). The former `notebook-runtime` module (ADR 0011) is absorbed here (ADR 0018) and its folder deleted. Snippets import the module crate directly. Every snippet below was executed against the current code; the ports' futures are non-`Send` by design (entity values may be non-`Send`), so examples drive them with the std-only `adapters::block_on::block_on` — no executor needed.

## Full pipeline: composed server + fn kernel + in-program client

The fn setup with the general hub, step by step (boundaries: client↔server via client-face ports, server↔kernel via frames; the document lives in the `ContentsService`, the callables in the kernel's `FnRegistry`):

1. **Setup** — compose `ComposedServer::new(provisioner, contents)` and accept the kernel-registry extension. The provisioner launches `FnKernelBackend` by kernel name; fns are registered in-program through `FnRegistry` (a wire client can only invoke). The contents service holds the notebook document whose cell carries the invocation `metadata.dynrt {fn, args}`.
2. **Session boot** — the client asks `create_or_get_session({path, kernel})`; the server fetches the notebook (`ContentsService::get`), propagates its `metadata` into `start_kernel` → `KernelProvisioner::launch`, and returns a `SessionModel` binding path ↔ kernel.
3. **Channel** — `connect_channels(kernel_id)`; in a real server this is the `WS /api/kernels/{id}/channels` route, here the in-program client over the hub.
4. **Execute** — the client sends `execute_request {code, cell_id}`; the server locates the cell in the stored document (`cell_by_id` → `ExecutionContext.cell_metadata`), skips vendor `dynrt.*` frames to the extensions, and forwards the rest to `KernelBackend::handle_request` (busy → execute → reply → idle, parent-correlated).
5. **Observe + save-back** — the client subscribed to the channel sees the iopub stream, awaits the correlated `execute_reply` (`ReplyWaiter`), and saves outputs back through `ContentsClient::save` (the server never writes outputs into the `.ipynb` itself).

```rust
use std::rc::Rc;
use dyn_rt_jupyter_notebook_runtime::adapters::block_on::block_on;
use dyn_rt_jupyter_notebook_runtime::adapters::client::InProgramClient;
use dyn_rt_jupyter_notebook_runtime::adapters::extensions::{InMemoryKernelRegistry, KernelRegistryExtension};
use dyn_rt_jupyter_notebook_runtime::adapters::kernel::fn_backend::FnKernelBackend;
use dyn_rt_jupyter_notebook_runtime::adapters::server::{ComposedServer, InMemoryContents};
use dyn_rt_jupyter_notebook_runtime::application::message::request;
use dyn_rt_jupyter_notebook_runtime::async_trait;
use dyn_rt_jupyter_notebook_runtime::domain::client::ports::{KernelClient, SessionClient};
use dyn_rt_jupyter_notebook_runtime::domain::extensions::{FnRegistry, KernelRegistryProvider};
use dyn_rt_jupyter_notebook_runtime::domain::kernel::{KernelBackend, KernelProvisioner, ProvisionerError};
use dyn_rt_jupyter_notebook_runtime::domain::models::{CreateSessionRequest, ExecutionContext, KernelSelection, KernelSpec};
use dyn_rt_jupyter_notebook_runtime::domain::wire::*;
use dyn_rt_reflect::{EntityMap, box_reflect, entity_map};

// a provisioner that launches the fn backend by name, listing specs from the kernel registry
struct FnProvisioner { registry: Rc<InMemoryKernelRegistry> }
#[async_trait(?Send)]
impl KernelProvisioner for FnProvisioner {
    async fn list_specs(&self) -> Result<Vec<KernelSpec>, ProvisionerError> {
        self.registry.list().await.map_err(|e| ProvisionerError::Adapter(Box::new(e)))
    }
    async fn launch(&self, name: &str, _md: Option<EntityMap>) -> Result<Box<dyn KernelBackend>, ProvisionerError> {
        assert_eq!(name, "dynrt-fn");
        let backend = FnKernelBackend::new();
        backend.register_fn("add", vec!["a".into(), "b".into()], Rc::new(|args| {
            Ok(entity_map! { "value" => args.get_i64("a").unwrap_or(0) + args.get_i64("b").unwrap_or(0) })
        })).map_err(|e| ProvisionerError::Adapter(Box::new(e)))?;
        Ok(Box::new(backend))
    }
}

let registry = Rc::new(InMemoryKernelRegistry::new().with_spec(KernelSpec {
    name: "dynrt-fn".into(), display_name: "dyn-rt fn".into(), language: "rust".into(), metadata: EntityMap::new(),
}));
let contents = Rc::new(InMemoryContents::new());
contents.put("report.ipynb", box_reflect(entity_map! {
    NB_CELLS => vec![entity_map! {
        CELL_TYPE => "code".to_string(), CELL_ID => "cell-1".to_string(), CELL_SOURCE => "add".to_string(),
        CELL_METADATA => entity_map! { DYNRT_METADATA => entity_map! {
            DYNRT_FN => "add".to_string(), DYNRT_ARGS => entity_map! { "a" => 10i64, "b" => 32i64 } } },
    }],
}));
let server = Rc::new(ComposedServer::new(Rc::new(FnProvisioner { registry: registry.clone() }), contents)
    .with_extension(Rc::new(KernelRegistryExtension::new(registry))));

// client over the server hub — never touches the kernel directly
let client = InProgramClient::over_server(server);
let session = block_on(client.create_or_get_session(CreateSessionRequest {
    path: "report.ipynb".into(), name: None, session_type: None,
    kernel: KernelSelection { name: "dynrt-fn".into() },
})).unwrap();
let channel = block_on(client.connect_channels(&session.kernel.id)).unwrap();
let req = request(&session.id, MSG_EXECUTE_REQUEST,
    entity_map! { CONTENT_CODE => "add".to_string(), CONTENT_CELL_ID => "cell-1".to_string() },
    JupyterChannel::Shell);
let ctx = ExecutionContext { session_id: session.id.clone(), notebook_metadata: EntityMap::new(), cell_metadata: None };
block_on(channel.send(req, &ctx)).unwrap();
// frames emitted on the channel: busy, execute_input, execute_result ({value:42} from the cell's args), execute_reply ok, idle
```

The sections below cover the absorbed in-process execution core (`Locator`/`KernelDispatcher`/`NotebookRuntime`), which remains for path-notebook/schema; the fn backend above no longer uses it.

## The moving parts

| Piece                     | Role                                                                                                                                                                                  |
| ------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `Locator`                 | resolves an opaque reference (`{notebook, cell}`, `{fn, args}`, …) into a cell entity                                                                                                 |
| `KernelDispatcher`        | resolves the concrete kernel for a cell (`prepare`, recorded at `metadata.dynrt.kernel`) and executes it (`execute`)                                                                  |
| `Context`                 | dispatcher-provided capabilities: `get(key, args)`; miss = explicit `capability_not_found`                                                                                            |
| `NotebookCellExecutor`    | executes exactly ONE located cell: `prepare_cell` / `execute_cell` (own error enum `NotebookCellExecutorError`)                                                                       |
| `NotebookRuntime`         | the PROVIDER port: `locator()` / `dispatcher()` / `cell_executor()` + `set_*` overrides; default `run(reference)` = locate → execute one cell, `prepare(reference)` = the cheap check |
| `ComposedNotebookRuntime` | the reference provider adapter (`adapters::runtimes`): `ComposedNotebookRuntime::new(locator, dispatcher)`                                                                            |

## Custom runtime: an in-memory locator + an echo dispatcher

Implement the two ports, compose with `ComposedNotebookRuntime::new`. The default `prepare` already records the resolved kernel id in the cell; here we also give the dispatcher a context (framework lineage on an `OverlayContext`, host capabilities in a `MapContext`):

```rust
use std::collections::HashMap;

use dyn_rt_jupyter_notebook_runtime::adapters::block_on::block_on;
use dyn_rt_jupyter_notebook_runtime::adapters::kernel::contexts::map::MapContext;
use dyn_rt_jupyter_notebook_runtime::adapters::kernel::contexts::overlay::OverlayContext;
use dyn_rt_jupyter_notebook_runtime::adapters::kernel::keys::{
    CTX_DISPATCHER_DESCRIPTOR, DESC_CONTRACTS, DESC_ID, DESC_KIND, DESC_LANGUAGES,
};
use dyn_rt_jupyter_notebook_runtime::domain::wire::{CELL_ID, CELL_SOURCE, CELL_TYPE, REF_CELL, REF_NOTEBOOK};
use dyn_rt_jupyter_notebook_runtime::adapters::kernel::runtimes::ComposedNotebookRuntime;
use dyn_rt_jupyter_notebook_runtime::domain::{
    Context, EntityMap, KernelDispatcher, KernelDispatcherError, Locator, LocatorError, box_reflect,
};
use dyn_rt_jupyter_notebook_runtime::{NotebookRuntime, async_trait, entity_map, kernel_id_of};
use dyn_rt_reflect::Reflect;

// ---- Locator: an in-memory notebook store --------------------------------
struct MemoryLocator {
    cells: HashMap<(String, String), EntityMap>,
}

#[async_trait(?Send)]
impl Locator for MemoryLocator {
    fn id(&self) -> &str {
        "memory"
    }

    async fn locate(&self, reference: &EntityMap) -> Result<EntityMap, LocatorError> {
        let notebook = reference
            .get_str(REF_NOTEBOOK)
            .ok_or_else(|| LocatorError::UnsupportedReference("reference missing 'notebook'".to_string()))?;
        let cell = reference
            .get_str(REF_CELL)
            .ok_or_else(|| LocatorError::UnsupportedReference("reference missing 'cell'".to_string()))?;
        self.cells
            .get(&(notebook.to_string(), cell.to_string()))
            .cloned()
            .ok_or_else(|| LocatorError::NotFound(format!("{notebook}/{cell}")))
    }
}

// ---- KernelDispatcher: echoes the cell source ------------------------------
struct EchoDispatcher;

#[async_trait(?Send)]
impl KernelDispatcher for EchoDispatcher {
    fn id(&self) -> &str {
        "echo"
    }

    // the descriptor rides on the PORT (default method): id/kind + the schemes,
    // contracts, languages this dispatcher serves — used by polyglot routing
    fn descriptor(&self) -> EntityMap {
        entity_map! {
            DESC_ID => "echo".to_string(),
            DESC_KIND => "dispatcher".to_string(),
            DESC_CONTRACTS => vec!["script".to_string()],
            DESC_LANGUAGES => vec!["text".to_string()],
        }
    }

    async fn context(&self) -> Result<Box<dyn Context>, KernelDispatcherError> {
        // framework lineage on the overlay; host capabilities in the inner map
        let mut answers = EntityMap::new();
        answers.insert(CTX_DISPATCHER_DESCRIPTOR, box_reflect(self.descriptor()));
        Ok(Box::new(OverlayContext {
            answers,
            inner: Box::new(MapContext::new(entity_map! { "app.name" => "docs".to_string() })),
        }))
    }

    async fn execute(&self, cell: &EntityMap, ctx: &dyn Context) -> Result<EntityMap, KernelDispatcherError> {
        let source = cell.get_str(CELL_SOURCE).unwrap_or_default().to_string();
        let app = ctx.get("app.name", None).await?; // explicit capability: a miss is an error
        let app = app.reflect_as_any().downcast_ref::<String>().cloned().unwrap_or_default();
        Ok(entity_map! {
            "output" => format!("{app} ran: {source}"),
        })
    }
}

fn main() {
    let mut cells = HashMap::new();
    cells.insert(
        ("nb.ipynb".to_string(), "c1".to_string()),
        entity_map! {
            CELL_TYPE => "code".to_string(),
            CELL_ID => "c1".to_string(),
            CELL_SOURCE => "print('hi')".to_string(),
        },
    );
    let runtime = ComposedNotebookRuntime::new(MemoryLocator { cells }, EchoDispatcher);

    // the provider port exposes all three ports (and lets callers override them):
    assert_eq!(runtime.locator().id(), "memory");
    assert_eq!(runtime.dispatcher().id(), "echo");
    // runtime.set_cell_executor(Box::new(my_custom_executor)); // swap any port

    // cheap executability check: resolves the kernel without executing
    let prepared = block_on(runtime.prepare(&entity_map! {
        REF_NOTEBOOK => "nb.ipynb".to_string(),
        REF_CELL => "c1".to_string(),
    }))
    .unwrap();
    assert_eq!(kernel_id_of(&prepared.cell), Some("echo")); // metadata.dynrt.kernel

    let result = block_on(runtime.run(&entity_map! {
        REF_NOTEBOOK => "nb.ipynb".to_string(),
        REF_CELL => "c1".to_string(),
    }))
    .unwrap();
    assert_eq!(result.get_str("output"), Some("docs ran: print('hi')"));
}
```

Adapter-owned errors extend the base enums mechanically — define your own error enum and box it into `KernelDispatcherError::Adapter(Box<dyn Error>)`; callers downcast via `std::error::Error::source()`.

## FnRuntime: register and call a function

The in-program Rust function runtime: `register(slug, required_args, handler)` on a `FnRuntime`, then `run({fn, args})`. `handler(…)` wraps a sync closure into the constant `Handler` signature `(ctx, args) → result entity`:

```rust
use dyn_rt_jupyter_notebook_runtime::adapters::block_on::block_on;
use dyn_rt_jupyter_notebook_runtime::adapters::kernel::runtimes::{FnRuntime, REF_ARGS, REF_FN, handler};
use dyn_rt_jupyter_notebook_runtime::{NotebookRuntime, entity_map};

let runtime = FnRuntime::new()
    .register("add", &["a", "b"], handler(|_ctx, args| {
        Ok(entity_map! { "value" => args.get_i64("a").unwrap_or(0) + args.get_i64("b").unwrap_or(0) })
    }))
    .into_runtime();

let result = block_on(runtime.run(&entity_map! {
    REF_FN => "add".to_string(),
    REF_ARGS => entity_map! { "a" => 1i64, "b" => 2i64 },
}))
.unwrap();
assert_eq!(result.get_i64("value"), Some(3));
```

## FnRuntime: host capabilities through the context

`with_capability(key, value)` exposes host capabilities; handlers read them via `ctx.get(key, args)` — an explicit lookup, a miss is an error. For async lookups implement `Handler` on your own struct with `#[async_trait(?Send)]` (re-exported at the crate root):

```rust
use dyn_rt_jupyter_notebook_runtime::adapters::block_on::block_on;
use dyn_rt_jupyter_notebook_runtime::adapters::kernel::runtimes::{FnRuntime, Handler, REF_ARGS, REF_FN};
use dyn_rt_jupyter_notebook_runtime::{Context, EntityMap, KernelDispatcherError, NotebookRuntime, async_trait, entity_map};
use dyn_rt_reflect::Reflect;

struct WhoAmI;

#[async_trait(?Send)]
impl Handler for WhoAmI {
    async fn call(&self, ctx: &dyn Context, _args: &EntityMap) -> Result<EntityMap, KernelDispatcherError> {
        let value = ctx.get("app.name", None).await?; // explicit capability lookup
        let name = value.reflect_as_any().downcast_ref::<String>().cloned().unwrap_or_default();
        Ok(entity_map! { "app" => name })
    }
}

let runtime = FnRuntime::new()
    .with_capability("app.name", "dyn-rt".to_string())
    .register("whoami", &[], Box::new(WhoAmI))
    .into_runtime();

let result = block_on(runtime.run(&entity_map! {
    REF_FN => "whoami".to_string(),
    REF_ARGS => entity_map! {},
}))
.unwrap();
assert_eq!(result.get_str("app"), Some("dyn-rt"));
```

## FnRuntime: hooks around every call

Hooks are adapter policy: put a `dynrt:hooks` entity (built with `hooks_entity`) into the capabilities and the fn dispatcher drives the hook cells around every handler call — `begin` (no input), `output` (input = the result; an empty returned entity keeps the original), `end` (no input). Each hook is itself a registered callable cell:

```rust
use dyn_rt_jupyter_notebook_runtime::adapters::block_on::block_on;
use dyn_rt_jupyter_notebook_runtime::adapters::kernel::hooks::hooks_entity;
use dyn_rt_jupyter_notebook_runtime::adapters::kernel::runtimes::{FnRuntime, REF_ARGS, REF_FN, handler};
use dyn_rt_jupyter_notebook_runtime::domain::wire::{
    CELL_ID, CELL_METADATA, CELL_SOURCE, CELL_TYPE, DYNRT_CONTRACT, DYNRT_FN, DYNRT_METADATA,
};
use dyn_rt_jupyter_notebook_runtime::domain::box_reflect;
use dyn_rt_jupyter_notebook_runtime::{EntityMap, entity_map};

fn hook_cell(slug: &str) -> EntityMap {
    let mut dynrt = EntityMap::new();
    dynrt.insert(DYNRT_CONTRACT, box_reflect("fn".to_string()));
    dynrt.insert(DYNRT_FN, box_reflect(slug.to_string()));
    let mut metadata = EntityMap::new();
    metadata.insert(DYNRT_METADATA, box_reflect(dynrt));
    entity_map! {
        CELL_TYPE => "code".to_string(),
        CELL_ID => slug.to_string(),
        CELL_SOURCE => "".to_string(),
        CELL_METADATA => metadata,
    }
}

let runtime = FnRuntime::new()
    .with_capability(
        "dynrt:hooks",
        hooks_entity(
            Some(hook_cell("log.begin")),
            Some(hook_cell("log.output")),
            Some(hook_cell("log.end")),
        ),
    )
    .register("log.begin", &[], handler(|_ctx, _args| {
        println!("begin");
        Ok(entity_map! {})
    }))
    .register("log.output", &[], handler(|_ctx, args| {
        println!("output (input present: {})", args.contains_key("input"));
        Ok(entity_map! {}) // empty result = keep the original output
    }))
    .register("log.end", &[], handler(|_ctx, _args| {
        println!("end");
        Ok(entity_map! {})
    }))
    .register("work", &[], handler(|_ctx, _args| Ok(entity_map! { "value" => 5i64 })))
    .into_runtime();

let result = block_on(runtime.run(&entity_map! {
    REF_FN => "work".to_string(),
    REF_ARGS => entity_map! {},
}))
.unwrap();
assert_eq!(result.get_i64("value"), Some(5));
// prints: begin / output (input present: true) / end
```

## FnRuntime: explicit errors

Unserved kinds are never a silent fallback: an unknown slug is `NotFound`, a missing required arg is the adapter-owned `FnError::MissingArg` (boxed into `KernelDispatcherError::Adapter`), a script cell through the fn dispatcher is `unsupported_signature`:

```rust
use dyn_rt_jupyter_notebook_runtime::adapters::block_on::block_on;
use dyn_rt_jupyter_notebook_runtime::adapters::kernel::runtimes::{FnRuntime, REF_ARGS, REF_FN, handler};
use dyn_rt_jupyter_notebook_runtime::{NotebookRuntime, entity_map};

let runtime = FnRuntime::new()
    .register("add", &["a", "b"], handler(|_ctx, _args| Ok(entity_map! {})))
    .into_runtime();

// unknown slug -> NotFound
let err = block_on(runtime.run(&entity_map! {
    REF_FN => "nope".to_string(),
    REF_ARGS => entity_map! {},
}))
.unwrap_err();
assert!(err.to_string().contains("no fn registered for slug \"nope\""));
// displays as: cell executor: dispatcher: no kernel found: no fn registered for slug "nope"

// missing required arg -> FnError::MissingArg
let err = block_on(runtime.run(&entity_map! {
    REF_FN => "add".to_string(),
    REF_ARGS => entity_map! { "a" => 1i64 },
}))
.unwrap_err();
assert!(err.to_string().contains("missing required arg \"b\" for fn \"add\""));
```

## FnRuntime: inline handler references (no registry entry)

A reference can carry the function itself instead of a slug —
`fn_inline(handler, args)` builds `{scheme: "fn", fn: <InlineHandler>, args}`.
The `FnLocator` stamps it at `metadata.dynrt.handler` and the `FnKernel` gives
it precedence over any slug. Inline handlers are in-program only: they are
never JSON-representable, so such references cannot cross a wire boundary.

```rust
use dyn_rt_jupyter_notebook_runtime::adapters::block_on::block_on;
use dyn_rt_jupyter_notebook_runtime::adapters::kernel::runtimes::{FnRuntime, fn_inline, handler};
use dyn_rt_jupyter_notebook_runtime::{NotebookRuntime, entity_map};

let runtime = FnRuntime::new().into_runtime(); // empty registry — the handler rides in the reference
let result = block_on(runtime.run(&fn_inline(
    handler(|_ctx, args| Ok(entity_map! { "value" => args.get_i64("n").unwrap_or(0) + 1 })),
    entity_map! { "n" => 41i64 },
)))
.unwrap();
assert_eq!(result.get_i64("value"), Some(42));
```

## Routing: port `id()`s, descriptors, and hint arrays

Every port has a stable `id()` (`FnLocator`/`FnKernel`: `"fn"`, the file-store
locator: `"notebook-file-store"`, …) and a `descriptor()` (`{id, kind, schemes?,
contracts?, languages?}`). References may carry OPTIONAL ordered hint arrays
`locators: [id, …]` / `kernels: [id, …]`; locators copy them into the resolved
cell (`metadata.dynrt.locators` / `.kernels`) and the polyglot routers use them
to pick the sub-port, stamping the resolved ids at `metadata.dynrt.locator` /
`metadata.dynrt.kernel` so the choice is introspectable all the way to
`execute`. The ready-made polyglot wiring (`PolyglotLocator`,
`PolyglotKernelDispatcher`, and the path-keyed registry on top) lives in the
**path-notebook** module — see [path-notebook.md](path-notebook.md).

```rust
use dyn_rt_jupyter_notebook_runtime::adapters::kernel::keys::{REF_KERNELS, REF_LOCATORS};
use dyn_rt_jupyter_notebook_runtime::entity_map;

let reference = entity_map! {
    "scheme" => "fn".to_string(),
    "fn" => "add".to_string(),
    "args" => entity_map! { "a" => 1i64, "b" => 2i64 },
    REF_LOCATORS => vec!["cell-ref".to_string()], // preferred locator ids, in order
    REF_KERNELS => vec!["fn".to_string()],        // preferred kernel ids, in order
};
```

## Locating cells from `.ipynb` files (feature `file-store`)

`NotebookFileStoreLocator` (id `"notebook-file-store"`) serves a directory of raw nbformat v4 `.ipynb` files; every document is validated against the official nbformat v4 JSON Schema (checked in at `libs/schemas/nbformat/v4/`) on load — invalid files never enter memory (`LocatorError::InvalidNotebook`). References are `{notebook: "relative/path.ipynb", cell: <id | index>}`:

```rust
// Cargo.toml: dyn-rt-jupyter-notebook-runtime = { version = "…", features = ["file-store"] }
use dyn_rt_jupyter_notebook_runtime::adapters::block_on::block_on;
use dyn_rt_jupyter_notebook_runtime::adapters::server::file_store::locators::notebook_file_store::NotebookFileStoreLocator;
use dyn_rt_jupyter_notebook_runtime::domain::Locator;
use dyn_rt_jupyter_notebook_runtime::domain::wire::{REF_CELL, REF_NOTEBOOK};
use dyn_rt_jupyter_notebook_runtime::entity_map;

let locator = NotebookFileStoreLocator::new("notebooks"); // id: "notebook-file-store"
let cell = block_on(locator.locate(&entity_map! {
    REF_NOTEBOOK => "hello.ipynb".to_string(),
    REF_CELL => "c1".to_string(), // cell id or index
}))
.unwrap();
```
