# Examples — `jsonpath-notebook` (Rust)

Module crate: `dyn-rt-jsonpath-notebook` (`libs/rust/notebook-runtime/jsonpath-notebook`, ADR 0013), in the `dyn-rt` facade as feature `jsonpath-notebook` (`dyn_rt::jsonpath_notebook`). The module is the **path-keyed contents service**: a `PathRegistry<EntityMap>` whose values are references (`{scheme, …props, sources?, kernels?}`), executed through a `NotebookRuntime` (ADR 0011). Every snippet below was executed against the current code; the ports' futures are non-`Send` by design, so examples drive them with the std-only `adapters::block_on::block_on`.

## The moving parts

| Piece                         | Role                                                                                                                                                                                                                                                                                                                                                                                                           |
| ----------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| reference                     | an open `EntityMap`: `scheme` + scheme props (`fn`, `args`, `cell`, …) + OPTIONAL ordered hint arrays `sources` / `kernels` (port `id()`s)                                                                                                                                                                                                                                                                     |
| `PathContentsService`         | the PORT (domain, extends the core `ContentsService`): `with_registry` / `with_registry_mut` + `runtime()` + default use cases `references_at` / `reference_at` / `cell_at` / `run_at` — no application layer                                                                                                                                                                                                  |
| `ComposedPathContentsService` | the ready-made wiring: the path store + the one default `ComposedNotebookRuntime`; `new(source, kernel)` takes ANY `SourceService` + `Kernel` (e.g. rust-fn's `FnSource` + `FnKernel`, or a remote pair), and `with_shared_runtime(Rc<ComposedNotebookRuntime>)` adopts an EXISTING shared runtime (several consumers, e.g. schema's two registries, share one) — jsonpath-notebook knows nothing about either |

jsonpath-notebook ships **no source, no kernel, and no router of its own**: hint routing (the `sources` / `contents` / `kernels` arrays, then `scheme`, `language`, `tags`, `capabilities`, then the default port) is done by notebook-runtime's default registries inside `ComposedNotebookRuntime` (ADR 0011 amendments 11/19), which the contents adapter holds — reachable via `runtime()` (`register_source` / `register_contents` / `register_kernel` / `set_default_*`). Sources/kernels come from elsewhere: core's `CellRefSource` (id `cell-ref`, serves inline `cell` references) or a backend crate like rust-fn. The resolved ids are stamped at `metadata.dynrt.source` / `.content` / `.kernel`.

A **default is explicit, never a `$` pattern**: `set_default(reference)` sets the default slot; `run_at(path, args, include_default)` triggers it only when no pattern matches. A root-level `$` / `$[*]` entry is just the least specific pattern (ADR 0012).

## Register references at paths and query them

```rust
use dyn_rt::notebook_runtime::adapters::block_on::block_on;
use dyn_rt::rust_fn::FnSource;
use dyn_rt::notebook_runtime::adapters::runtimes::{fn_ref, handler};
use dyn_rt::notebook_runtime::entity_map;
use dyn_rt::jsonpath::{SetMode, parse};
use dyn_rt::jsonpath_notebook::{ComposedPathContentsService, PathContentsService};

let kernel = FnSource::new().register(
    "normalize",
    &["value"],
    handler(|_ctx, args| Ok(entity_map! { "value" => args.get_i64("value").unwrap_or(0) * 100 })),
);
let mut nb = ComposedPathContentsService::new(kernel, dyn_rt::rust_fn::FnKernel::new());
nb.register_ref("book-price", "$.store.book[*].price", fn_ref("normalize", entity_map! {}), SetMode::FailIfExists).unwrap();
nb.register_ref("price-anywhere", "$..price", fn_ref("normalize", entity_map! {}), SetMode::FailIfExists).unwrap();
nb.set_default(fn_ref("normalize", entity_map! {})); // the EXPLICIT default slot

// references_at: ALL pattern matches, best score first (wildcard beats descent);
// the default slot is NOT among them
let concrete = parse("$.store.book[0].price");
let names: Vec<String> = nb.references_at(&concrete).iter().map(|(entry, _)| entry.name.clone()).collect();
assert_eq!(names, vec!["book-price", "price-anywhere"]);
assert_eq!(nb.reference_at(&concrete).unwrap().name, "book-price");
```

## `run_at`: execute the best match, args embedded

```rust
use dyn_rt::notebook_runtime::adapters::block_on::block_on;
use dyn_rt::rust_fn::FnSource;
use dyn_rt::notebook_runtime::adapters::runtimes::{fn_ref, handler};
use dyn_rt::notebook_runtime::entity_map;
use dyn_rt::jsonpath::{SetMode, parse};
use dyn_rt::jsonpath_notebook::{ComposedPathContentsService, PathContentsService};

let kernel = FnSource::new().register(
    "normalize",
    &["value"],
    handler(|_ctx, args| Ok(entity_map! { "value" => args.get_i64("value").unwrap_or(0) * 100 })),
);
let mut nb = ComposedPathContentsService::new(kernel, dyn_rt::rust_fn::FnKernel::new());
nb.register_ref("book-price", "$.store.book[*].price", fn_ref("normalize", entity_map! {}), SetMode::FailIfExists).unwrap();
nb.set_default(fn_ref("normalize", entity_map! {}));

// best pattern match runs; args are embedded at cell.metadata.dynrt.args
let out = block_on(nb.run_at(&parse("$.store.book[2].price"), Some(&entity_map! { "value" => 5i64 }), false)).unwrap();
assert_eq!(out.get_i64("value"), Some(500));

// a path with NO pattern match: the explicit default runs only when asked...
let other = parse("$.cart.total");
let out = block_on(nb.run_at(&other, Some(&entity_map! { "value" => 2i64 }), true)).unwrap();
assert_eq!(out.get_i64("value"), Some(200));
// ...otherwise it is an explicit NotFound (no implicit default from `$`)
let err = block_on(nb.run_at(&other, None, false)).unwrap_err();
assert!(err.to_string().contains("source: reference not found: $.cart.total"));
```

## One shared default runtime — both entry points

The path store holds the ONE default `ComposedNotebookRuntime` (created by `new`, or adopted via `with_shared_runtime`). Register it into the runtime's contents registry and the runtime's OWN pipeline resolves `{scheme: "path", path: …}` references through the path store — while plain fn references still route through the fn source on the same runtime:

```rust
use std::rc::Rc;
use dyn_rt::notebook_runtime::adapters::block_on::block_on;
use dyn_rt::notebook_runtime::adapters::keys::REF_SCHEME;
use dyn_rt::notebook_runtime::adapters::runtimes::{ComposedNotebookRuntime, fn_ref, handler};
use dyn_rt::notebook_runtime::{NotebookRuntime, entity_map};
use dyn_rt::rust_fn::{FnKernel, FnSource};
use dyn_rt::jsonpath::{SetMode, parse};
use dyn_rt::jsonpath_notebook::{ComposedPathContentsService, PathContentsService};

let source = FnSource::new().register(
    "normalize",
    &["value"],
    handler(|_ctx, args| Ok(entity_map! { "value" => args.get_i64("value").unwrap_or(0) * 100 })),
);
let runtime = Rc::new(ComposedNotebookRuntime::with(source, FnKernel::new()));
let mut nb = ComposedPathContentsService::with_shared_runtime(runtime.clone());
nb.register_ref("book-price", "$.store.book[*].price", fn_ref("normalize", entity_map! {}), SetMode::FailIfExists).unwrap();

// entry point 1: the contents service's run_at, executed through the shared runtime
let out = block_on(nb.run_at(&parse("$.store.book[0].price"), Some(&entity_map! { "value" => 5i64 }), false)).unwrap();
assert_eq!(out.get_i64("value"), Some(500));

// entry point 2: the default runtime's own pipeline — register the path store as a
// contents service; {scheme:"path", …} references route to it by scheme
runtime.contents_registry().register(Rc::new(nb));
let out = block_on(runtime.run_with_args(
    &entity_map! { REF_SCHEME => "path".to_string(), "path" => "$.store.book[1].price".to_string() },
    &entity_map! { "value" => 2i64 },
)).unwrap();
assert_eq!(out.get_i64("value"), Some(200));

// plain fn references still run on the same runtime (source fallback)
let out = block_on(runtime.run(&fn_ref("normalize", entity_map! { "value" => 3i64 }))).unwrap();
assert_eq!(out.get_i64("value"), Some(300));
```

## Inline handler references (in-program only)

`fn_inline(handler, args)` embeds the function itself in the reference; the cell carries the pointer, so no registry entry is needed. Never JSON-representable — these references cannot cross a wire boundary.

```rust
use dyn_rt::notebook_runtime::adapters::block_on::block_on;
use dyn_rt::rust_fn::FnSource;
use dyn_rt::notebook_runtime::adapters::runtimes::{fn_inline, handler};
use dyn_rt::notebook_runtime::entity_map;
use dyn_rt::jsonpath::{SetMode, parse};
use dyn_rt::jsonpath_notebook::{ComposedPathContentsService, PathContentsService};

let mut nb = ComposedPathContentsService::new(FnSource::new(), dyn_rt::rust_fn::FnKernel::new());
nb.register_ref(
    "inline",
    "$.inline.x",
    fn_inline(handler(|_ctx, args| Ok(entity_map! { "value" => args.get_i64("n").unwrap_or(0) + 1 })), entity_map! {}),
    SetMode::FailIfExists,
)
.unwrap();
let out = block_on(nb.run_at(&parse("$.inline.x"), Some(&entity_map! { "n" => 41i64 }), false)).unwrap();
assert_eq!(out.get_i64("value"), Some(42));
```

## Hint routing: the shared default runtime picks the sub-ports

Register extra ports on the registry's runtime (`runtime()` — the registry-like methods take `&self`, so ports are managed through it); a reference's `sources` hint picks the source, the `kernels` hint (stamped into the cell) picks the dispatcher at `prepare`, and the resolved ids are stamped on the cell:

```rust
use dyn_rt::rust_fn::{FN_ID, FnSource};
use dyn_rt::notebook_runtime::adapters::block_on::block_on;
use dyn_rt::notebook_runtime::adapters::keys::{REF_KERNELS, REF_SOURCES};
use dyn_rt::notebook_runtime::adapters::runtimes::{fn_ref, handler};
use dyn_rt::notebook_runtime::{NotebookRuntime, box_reflect, entity_map, kernel_id_of};
use dyn_rt::jsonpath::{SetMode, parse};
use dyn_rt::jsonpath_notebook::{ComposedPathContentsService, PathContentsService};
use dyn_rt::notebook_runtime::adapters::sources::{CELL_REF_ID, CellRefSource};

let fn_source = FnSource::new().register(
    "mul",
    &["a", "b"],
    handler(|_ctx, args| Ok(entity_map! { "value" => args.get_i64("a").unwrap_or(0) * args.get_i64("b").unwrap_or(0) })),
);
// any ports: here the fn source (owns the registry) + a plain fn kernel;
// a cell-ref source can be added too — jsonpath-notebook knows nothing about either
let mut nb = ComposedPathContentsService::new(fn_source.clone(), dyn_rt::rust_fn::FnKernel::new());
// register the bare fn source (id "fn") on the same shared runtime — its clone
// SHARES the registry
nb.runtime().register_source(Box::new(fn_source)).unwrap();
nb.runtime().register_source(Box::new(CellRefSource::new())).unwrap();
nb.runtime().set_default_source(CELL_REF_ID).unwrap();

// a reference whose sources hint names "fn" routes through the fn source
let mut reference = fn_ref("mul", entity_map! { "a" => 3i64, "b" => 4i64 });
reference.insert(REF_SOURCES, box_reflect(vec![FN_ID.to_string()]));
reference.insert(REF_KERNELS, box_reflect(vec![FN_ID.to_string()]));
nb.register_ref("math.mul", "$.math.mul", reference.clone(), SetMode::FailIfExists).unwrap();

// prepare is the cheap check: it resolves and records the kernel id, no execution
let prepared = block_on(nb.runtime().prepare(&reference)).unwrap();
assert_eq!(kernel_id_of(&prepared.cell), Some(FN_ID)); // metadata.dynrt.kernel

let out = block_on(nb.run_at(&parse("$.math.mul"), None, false)).unwrap();
assert_eq!(out.get_i64("value"), Some(12));
```

An unknown `metadata.dynrt.kernel` hint is an explicit `NotFound` (never a silent fallback); unknown entries in the `kernels` hint ARRAY are skipped — hints are ordered preferences, the default serves last.

## Custom ports in a jsonpath-notebook

`ComposedPathContentsService::new(source, kernel)` accepts ANY `SourceService` + `Kernel` — implement the ports as in [notebook-runtime.md](notebook-runtime.md) (custom store, custom executor, host capabilities via `Context`), register their references at paths, and the same `references_at` / `run_at` use cases work unchanged. Each consumer (schema validator/converter registries, metadatamodel hooks, UI event handlers) defines its own rules for its jsonpath-notebook — e.g. mixing callable fns and remotely-fetched script cells — by choosing its own sources/dispatchers.
