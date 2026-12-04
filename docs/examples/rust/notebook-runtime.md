# Examples — `notebook-runtime` (Rust)

Module crate: `dyn-rt-notebook-runtime` (`libs/rust/notebook-runtime/core`, ADR 0011), also in the `dyn-rt` facade as feature `notebook-runtime` (`dyn_rt::notebook_runtime`; `notebook-runtime-file-store` adds the `.ipynb` source + schema validation). Snippets import the module crate directly. Every snippet below was executed against the current code; the ports' futures are non-`Send` by design (entity values may be non-`Send`), so examples drive them with the std-only `adapters::block_on::block_on` — no executor needed.

## The moving parts

| Piece                     | Role                                                                                                                                                                                                                                                                                                                         |
| ------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `SourceService`           | resolves an opaque reference (`{notebook, cell}`, `{fn, args}`, …) into a cell entity — sources OWN the cells (local files, remote, in-memory)                                                                                                                                                                               |
| `ContentsService`         | the curated content store: `retrieve(reference)` resolves a curated reference and proxies the fetch to the owning source; optional `save`/`delete`/`list` (default `NotImplemented`)                                                                                                                                         |
| `Kernel`                  | the LEAF executor: `prepare(cell)` / `execute(cell, ctx)` / `execute_events` — runs one prepared cell                                                                                                                                                                                                                        |
| `KernelDispatcher`        | the kernel-side proxy/registry: resolves the concrete `Kernel` for a cell (`prepare`, recorded at `metadata.dynrt.kernel`) and delegates `execute`; the default is the `KernelRegistry` adapter                                                                                                                              |
| `Context`                 | dispatcher-provided capabilities: `get(key, args)`; miss = explicit `capability_not_found`                                                                                                                                                                                                                                   |
| `NotebookCellExecutor`    | executes exactly ONE located cell: `prepare_cell` / `execute_cell` (own error enum `NotebookCellExecutorError`)                                                                                                                                                                                                              |
| `NotebookRuntime`         | the PROVIDER port: `source()` / `contents()` / `dispatcher()` / `cell_executor()` + `set_*` overrides + `register_*`/`list_*`/`set_default_*` registry methods; default `run(reference)` = `contents().retrieve` (curated contents first, source fallback) → execute one cell, `prepare(reference)` = the cheap check        |
| `ComposedNotebookRuntime` | the reference provider adapter (`adapters::runtimes`): `ComposedNotebookRuntime::with(source, kernel)` or `with_contents(contents, source, kernel)`; the routing lives in its three default registries — `SourceRegistry` (`sources/`), `ContentsRegistry` (`contents/`, source fallback), `KernelRegistry` (`dispatchers/`) |

## Custom runtime: an in-memory source + an echo kernel

Implement the two LEAF ports (`SourceService` + `Kernel`) and compose with `ComposedNotebookRuntime::with` — the default registries do the routing, and the kernel registry's `prepare` records the resolved kernel id in the cell; here we also give the kernel a context (framework lineage on an `OverlayContext`, host capabilities in a `MapContext`):

```rust
use std::collections::HashMap;

use dyn_rt_notebook_runtime::adapters::block_on::block_on;
use dyn_rt_notebook_runtime::adapters::contexts::map::MapContext;
use dyn_rt_notebook_runtime::adapters::contexts::overlay::OverlayContext;
use dyn_rt_notebook_runtime::adapters::keys::{
    CTX_DISPATCHER_DESCRIPTOR, DESC_CONTRACTS, DESC_ID, DESC_KIND, DESC_LANGUAGES,
};
use dyn_rt_notebook_runtime::domain::nbformat::{CELL_ID, CELL_SOURCE, CELL_TYPE, REF_CELL, REF_NOTEBOOK};
use dyn_rt_notebook_runtime::adapters::runtimes::ComposedNotebookRuntime;
use dyn_rt_notebook_runtime::domain::{
    Context, EntityMap, Kernel, KernelError, SourceService, SourceError, box_reflect,
};
use dyn_rt_notebook_runtime::{NotebookRuntime, async_trait, entity_map, kernel_id_of};
use dyn_rt_reflect::Reflect;

// ---- SourceService: an in-memory notebook store --------------------------------
struct MemorySource {
    cells: HashMap<(String, String), EntityMap>,
}

#[async_trait(?Send)]
impl SourceService for MemorySource {
    fn id(&self) -> &str {
        "memory"
    }

    async fn retrieve(&self, reference: &EntityMap) -> Result<EntityMap, SourceError> {
        let notebook = reference
            .get_str(REF_NOTEBOOK)
            .ok_or_else(|| SourceError::UnsupportedReference("reference missing 'notebook'".to_string()))?;
        let cell = reference
            .get_str(REF_CELL)
            .ok_or_else(|| SourceError::UnsupportedReference("reference missing 'cell'".to_string()))?;
        self.cells
            .get(&(notebook.to_string(), cell.to_string()))
            .cloned()
            .ok_or_else(|| SourceError::NotFound(format!("{notebook}/{cell}")))
    }
}

// ---- Kernel: echoes the cell source ---------------------------------------
struct EchoKernel;

#[async_trait(?Send)]
impl Kernel for EchoKernel {
    fn id(&self) -> &str {
        "echo"
    }

    // the descriptor rides on the PORT (default method): id/kind + the schemes,
    // contracts, languages this dispatcher serves — used by hint routing
    fn descriptor(&self) -> EntityMap {
        entity_map! {
            DESC_ID => "echo".to_string(),
            DESC_KIND => "kernel".to_string(),
            DESC_CONTRACTS => vec!["script".to_string()],
            DESC_LANGUAGES => vec!["text".to_string()],
        }
    }

    async fn context(&self) -> Result<Box<dyn Context>, KernelError> {
        // framework lineage on the overlay; host capabilities in the inner map
        let mut answers = EntityMap::new();
        answers.insert(CTX_DISPATCHER_DESCRIPTOR, box_reflect(self.descriptor()));
        Ok(Box::new(OverlayContext {
            answers,
            inner: Box::new(MapContext::new(entity_map! { "app.name" => "docs".to_string() })),
        }))
    }

    async fn execute(&self, cell: &EntityMap, ctx: &dyn Context) -> Result<EntityMap, KernelError> {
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
    let runtime = ComposedNotebookRuntime::with(MemorySource { cells }, EchoKernel);

    // the provider port exposes all three ports (and lets callers override them):
    // the provider port exposes the DEFAULT REGISTRIES (the leaf ports are registered in them):
    assert_eq!(runtime.source().id(), "source-registry");
    assert_eq!(runtime.dispatcher().id(), "kernel-registry");
    assert!(runtime.list_sources().unwrap().iter().any(|d| d.get_str("id") == Some("memory")));
    assert!(runtime.list_kernels().unwrap().iter().any(|d| d.get_str("id") == Some("echo")));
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

Adapter-owned errors extend the base enums mechanically — define your own error enum and box it into `KernelError::Adapter(Box<dyn Error>)`; callers downcast via `std::error::Error::source()`.

## The fn backend on the default runtime: register and call a function

The in-program Rust function backend: `register(slug, required_args, handler)` on the `FnSource` (the registry lives in the `FnSource`; the `FnKernel` only executes the function pointer the resolved cell carries — ADR 0011 amendment 15), then register the leaf ports into the ONE default `ComposedNotebookRuntime` (`with_contents(source.clone(), source, kernel)` — `FnBackend::into_runtime()` is the shortcut) and `run(fn_ref(...))`. `handler(…)` wraps a sync closure into the constant `Handler` signature `(ctx, args) → result entity`:

```rust
use dyn_rt_notebook_runtime::adapters::block_on::block_on;
use dyn_rt_notebook_runtime::adapters::runtimes::{ComposedNotebookRuntime, fn_ref, handler};
use dyn_rt_notebook_runtime::{NotebookRuntime, entity_map};
use dyn_rt_rust_fn::{FnKernel, FnSource};

let source = FnSource::new().register("add", &["a", "b"], handler(|_ctx, args| {
    Ok(entity_map! { "value" => args.get_i64("a").unwrap_or(0) + args.get_i64("b").unwrap_or(0) })
}));
// the ONE default runtime: fn source as default contents AND source, fn kernel as
// default kernel (FnBackend::new()...into_runtime() is the shortcut for this wiring)
let runtime = ComposedNotebookRuntime::with_contents(source.clone(), source, FnKernel::new());

let result = block_on(runtime.run(&fn_ref("add", entity_map! { "a" => 1i64, "b" => 2i64 }))).unwrap();
assert_eq!(result.get_i64("value"), Some(3));
```

## FnBackend: host capabilities through the context

`with_capability(key, value)` exposes host capabilities; handlers read them via `ctx.get(key, args)` — an explicit lookup, a miss is an error. For async lookups implement `Handler` on your own struct with `#[async_trait(?Send)]` (re-exported at the crate root):

```rust
use dyn_rt_notebook_runtime::adapters::block_on::block_on;
use dyn_rt_notebook_runtime::adapters::runtimes::{ComposedNotebookRuntime, fn_ref};
use dyn_rt_rust_fn::{FnKernel, FnSource, Handler};
use dyn_rt_notebook_runtime::{Context, EntityMap, KernelError, NotebookRuntime, async_trait, entity_map};
use dyn_rt_reflect::Reflect;

struct WhoAmI;

#[async_trait(?Send)]
impl Handler for WhoAmI {
    async fn call(&self, ctx: &dyn Context, _args: &EntityMap) -> Result<EntityMap, KernelError> {
        let value = ctx.get("app.name", None).await?; // explicit capability lookup
        let name = value.reflect_as_any().downcast_ref::<String>().cloned().unwrap_or_default();
        Ok(entity_map! { "app" => name })
    }
}

let source = FnSource::new().register("whoami", &[], Box::new(WhoAmI));
let kernel = FnKernel::new().with_capability("app.name", "dyn-rt".to_string());
let runtime = ComposedNotebookRuntime::with_contents(source.clone(), source, kernel);

let result = block_on(runtime.run(&fn_ref("whoami", entity_map! {}))).unwrap();
assert_eq!(result.get_str("app"), Some("dyn-rt"));
```

## FnBackend: hooks around every call

Hooks are adapter policy: put a `dynrt:hooks` entity (built with `hooks_entity`) into the capabilities and the fn dispatcher drives the hook cells around every handler call — `begin` (no input), `output` (input = the result; an empty returned entity keeps the original), `end` (no input). Each hook is itself a registered fn — its cell is LOCATED through the fn source, so it carries the function pointer:

```rust
use dyn_rt_notebook_runtime::adapters::block_on::block_on;
use dyn_rt_notebook_runtime::adapters::hooks::hooks_entity;
use dyn_rt_notebook_runtime::adapters::runtimes::{ComposedNotebookRuntime, fn_ref, handler};
use dyn_rt_rust_fn::{FnKernel, FnSource};
use dyn_rt_notebook_runtime::{SourceService, NotebookRuntime, entity_map};

let source = FnSource::new()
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
    .register("work", &[], handler(|_ctx, _args| Ok(entity_map! { "value" => 5i64 })));

// hook cells are located through the fn source (slug -> pointer in the cell)
let hooks = hooks_entity(
    Some(block_on(source.retrieve(&fn_ref("log.begin", entity_map! {}))).unwrap()),
    Some(block_on(source.retrieve(&fn_ref("log.output", entity_map! {}))).unwrap()),
    Some(block_on(source.retrieve(&fn_ref("log.end", entity_map! {}))).unwrap()),
);
let kernel = FnKernel::new().with_capability("dynrt:hooks", hooks);
let runtime = ComposedNotebookRuntime::with_contents(source.clone(), source, kernel);

let result = block_on(runtime.run(&fn_ref("work", entity_map! {}))).unwrap();
assert_eq!(result.get_i64("value"), Some(5));
// prints: begin / output (input present: true) / end
```

## FnBackend: explicit errors

Unserved kinds are never a silent fallback: an unknown slug is a `SourceError::NotFound` AT LOCATE (the source owns the registry — the kernel never sees it), a missing required arg is the adapter-owned `FnError::MissingArg` at execute (boxed into `KernelError::Adapter`; args merged by `run_with_args` count), a script cell through the fn dispatcher is `unsupported_signature`:

```rust
use dyn_rt_notebook_runtime::adapters::block_on::block_on;
use dyn_rt_notebook_runtime::adapters::runtimes::{ComposedNotebookRuntime, fn_ref, handler};
use dyn_rt_notebook_runtime::{NotebookRuntime, entity_map};
use dyn_rt_rust_fn::{FnKernel, FnSource};

let source = FnSource::new().register("add", &["a", "b"], handler(|_ctx, _args| Ok(entity_map! {})));
let runtime = ComposedNotebookRuntime::with_contents(source.clone(), source, FnKernel::new());

// unknown slug -> NotFound at retrieve (the source owns the registry)
let err = block_on(runtime.run(&fn_ref("nope", entity_map! {}))).unwrap_err();
assert!(err.to_string().contains("no fn registered for slug \"nope\""));
// displays as: contents: source: reference not found: no fn registered for slug "nope"
// (the run pipeline resolves the cell through contents(), which falls back to the source)

// missing required arg -> FnError::MissingArg
let err = block_on(runtime.run(&fn_ref("add", entity_map! { "a" => 1i64 }))).unwrap_err();
assert!(err.to_string().contains("missing required arg \"b\" for fn \"add\""));
```

## FnBackend: inline handler references (no registry entry)

A reference can carry the function itself instead of a slug —
`fn_inline(handler, args)` builds `{scheme: "fn", fn: <InlineHandler>, args}`.
The `FnSource` stamps it at `metadata.dynrt.handler` (a slug reference is
likewise resolved into the pointer at retrieve time); the `FnKernel` just executes
the pointer the cell carries. Inline handlers are in-program only: they are
never JSON-representable, so such references cannot cross a wire boundary.

```rust
use dyn_rt_notebook_runtime::adapters::block_on::block_on;
use dyn_rt_notebook_runtime::adapters::runtimes::{ComposedNotebookRuntime, fn_inline, handler};
use dyn_rt_notebook_runtime::{NotebookRuntime, entity_map};
use dyn_rt_rust_fn::{FnKernel, FnSource};

let source = FnSource::new(); // empty registry — the handler rides in the reference
let runtime = ComposedNotebookRuntime::with_contents(source.clone(), source, FnKernel::new());
let result = block_on(runtime.run(&fn_inline(
    handler(|_ctx, args| Ok(entity_map! { "value" => args.get_i64("n").unwrap_or(0) + 1 })),
    entity_map! { "n" => 41i64 },
)))
.unwrap();
assert_eq!(result.get_i64("value"), Some(42));
```

## Routing: port `id()`s, descriptors, and hint arrays

Every port has a stable `id()` (`FnSource`/`FnKernel`: `"fn"`, the file-store
source: `"notebook-file-store"`, the jsonpath contents: `"jsonpath"`, …) and a
`descriptor()` (`{id, kind, schemes?, contracts?, languages?, tags?, capabilities?}`;
`kind` is `"source"` | `"contents"` | `"dispatcher"`). Routing lives in the ONE
default runtime, `ComposedNotebookRuntime` (ADR 0011 amendments 11/18): it IS the
`SourceService` + `ContentsService` + `KernelDispatcher` registry — `register_source` /
`register_contents` / `register_kernel` / `list_*` / `set_default_*` / `unregister_*`
on the `NotebookRuntime` port (default bodies return `NotImplemented`, so a plain
single-port runtime stays valid). The run pipeline resolves the cell through
`contents()` first (curated contents services, falling back to the sources), so a
curated reference and a raw source reference execute identically; resolved ids are
stamped at `metadata.dynrt.content` / `.source` / `.kernel`. References may carry
OPTIONAL ordered hint arrays `sources: [id, …]` / `contents: [id, …]` /
`kernels: [id, …]` (plus `scheme`, `language`, `tags`, `capabilities` — array order =
importance, then the default port); they are copied into the resolved cell
(`metadata.dynrt.sources` / `.contents` / `.kernels`) so the choice is
introspectable all the way to `execute`. To share ONE kernel
instance across several runtimes, wrap it in `SharedDispatcher`
(`adapters::runtimes::SharedDispatcher`). The path-keyed contents service on top
lives in the **jsonpath-notebook** module — see [jsonpath-notebook.md](jsonpath-notebook.md).

```rust
use dyn_rt_notebook_runtime::adapters::keys::{REF_KERNELS, REF_SOURCES};
use dyn_rt_notebook_runtime::entity_map;

let reference = entity_map! {
    "scheme" => "fn".to_string(),
    "fn" => "add".to_string(),
    "args" => entity_map! { "a" => 1i64, "b" => 2i64 },
    REF_SOURCES => vec!["cell-ref".to_string()], // preferred source ids, in order
    REF_KERNELS => vec!["fn".to_string()],        // preferred kernel ids, in order
};
```

## Locating cells from `.ipynb` files (feature `file-store`)

`NotebookFileStoreSource` (id `"notebook-file-store"`) serves a directory of raw nbformat v4 `.ipynb` files; every document is validated against the official nbformat v4 JSON Schema (checked in at `libs/schemas/nbformat/v4/`) on load — invalid files never enter memory (`SourceError::InvalidNotebook`). References are `{notebook: "relative/path.ipynb", cell: <id | index>}`:

```rust
// Cargo.toml: dyn-rt-notebook-runtime = { version = "…", features = ["file-store"] }
use dyn_rt_notebook_runtime::adapters::block_on::block_on;
use dyn_rt_notebook_runtime::adapters::sources::notebook_file_store::NotebookFileStoreSource;
use dyn_rt_notebook_runtime::domain::SourceService;
use dyn_rt_notebook_runtime::domain::nbformat::{REF_CELL, REF_NOTEBOOK};
use dyn_rt_notebook_runtime::entity_map;

let source = NotebookFileStoreSource::new("notebooks"); // id: "notebook-file-store"
let cell = block_on(source.retrieve(&entity_map! {
    REF_NOTEBOOK => "hello.ipynb".to_string(),
    REF_CELL => "c1".to_string(), // cell id or index
}))
.unwrap();
```
