# dyn-rt-jsonpath-notebook

The dyn-rt **jsonpath-notebook module**: the **JSONPath-keyed contents service** — a `PathRegistry<EntityMap>` (from `dyn-rt-jsonpath`) whose values are _source references_ (`{scheme, …props, sources?, content?, kernels?}`), retrieved + executed through a `NotebookRuntime` (ADR 0011, ADR 0013). This is how the dyn-rt modules embed "notebook-backed hooks" at JSONPaths: schema validators/converters, metadatamodel field/group hooks, UI event handlers, custom chart/map drawers — anything that wants a path-keyed registry of executable references.

## The pieces

- **Reference** (domain, `reference`): an open `EntityMap` a `SourceService` resolves into a cell. Standard keys: `scheme` (how to resolve), scheme-specific props (`fn`, `args`, `cell`, `path`, `uri`, …), and the OPTIONAL ordered routing hints `sources` / `contents` / `kernels` (arrays of port `id()`s). Hints are stamped into the resolved cell (`metadata.dynrt.sources`/`contents`/`kernels`) and the resolved ids are recorded (`metadata.dynrt.source` / `.content` / `.kernel`), so the routing choice tracks all the way to `execute`.
- **Reference constructors** (notebook-runtime `adapters::runtimes`): `fn_ref(slug, args)` — a wire-safe `{scheme:"fn", fn:"slug", args}`; `fn_inline(handler, args)` — carries the handler itself (`InlineHandler`), in-program only (never JSON-representable).
- **Port** (domain): `PathContentsService` — EXTENDS the core notebook-runtime `ContentsService` port (ADR 0011 amendment 18 / ADR 0013 amendment 7). The core port gives `retrieve({path})` (score the store, proxy the winning reference to the runtime's contents/sources), `save`/`delete({path})`, `list()`; the path port adds `with_registry` / `with_registry_mut` (scoped access to the store) + `runtime()` plus default use cases: `references_at(path)` (ALL pattern matches, best score first — the try-all walk order), `reference_at(path)` (best match), `cell_at(path, include_default)` (retrieve the cell through `runtime().contents()`), `run_at(path, args, include_default)` (retrieve + execute the best match; `include_default` triggers the explicit `default_reference()` slot when no pattern matches, else `NotFound`). No application layer: the defaults live on the port. Note: a root-level `$`/`$[*]` pattern is just the least specific pattern — it is never treated as "the default"; a default is always an explicit slot (`set_default` on the `JsonPathContentsService` adapter) triggered by a flag.
- **Adapters**: `JsonPathContentsService` ONLY (the ready-made wiring: path store + the one default `DynRtNotebookRuntime`; it also implements the CORE `ContentsService` — id `"jsonpath"`, schemes `["path"]` — so it can be registered into any runtime via `register_contents`). jsonpath-notebook provides NO source, NO kernel, and NO router of its own — `new(source, kernel)` takes ANY `SourceService` + `Kernel` (e.g. the `dyn-rt-rust-fn` crate's `FnSource` + `FnKernel`, or a remote source + remote-execution kernel), and hint routing (the `sources`/`contents`/`kernels` arrays, then scheme, tags, capabilities, then the default) lives in notebook-runtime's default registries inside `DynRtNotebookRuntime`, which the contents adapter holds and exposes via `runtime()` (registry-like methods take `&self`; `runtime_rc()` gives the shared `Rc`). `with_shared_runtime(Rc<DynRtNotebookRuntime>)` adopts an EXISTING shared runtime instead of creating one — this is how several consumers (e.g. schema's validator + converter registries) share ONE `DynRtNotebookRuntime` (ADR 0011 amendment 20).

Matching is the jsonpath module's lineage scoring: exact paths first, then wildcards, then recursive descent, then root-level (least specific) — so a registry entry at `$.store.book[*].price` beats one at `$..price`. The "default" is NOT a `$` pattern: set it explicitly with `set_default(...)` and trigger it with `run_at(path, args, /* include_default = */ true)` only when no pattern matches.

## Example — one shared default runtime

There is ONE default runtime (`DynRtNotebookRuntime`, ADR 0011 amendments 19/20); jsonpath-notebook owns no runtime of its own. The fn backend ships only leaf adapters (`FnSource` + `FnKernel`), registered into the runtime as defaults; the path store adopts that runtime via `with_shared_runtime`:

```rust
use std::rc::Rc;
use dyn_rt_rust_fn::{FnKernel, FnSource};
use dyn_rt_notebook_runtime::adapters::block_on::block_on;
use dyn_rt_notebook_runtime::adapters::keys::REF_SCHEME;
use dyn_rt_notebook_runtime::adapters::runtimes::{DynRtNotebookRuntime, InlineHandler, fn_ref, handler};
use dyn_rt_notebook_runtime::adapters::sources::CellRefSource;
use dyn_rt_notebook_runtime::{NotebookRuntime, box_reflect, entity_map};
use dyn_rt_jsonpath::{RegexPathTokenizer, SetMode, parse_path};
use dyn_rt_jsonpath_notebook::{JsonPathContentsService, PathContentsService};

// the one default runtime; the fn leaf adapters become its default source/kernel
let fn_source = FnSource::new().register(
    "normalize_price",
    &["value"],
    handler(|_ctx, args| Ok(entity_map! { "value" => args.get_i64("value").unwrap_or(0) * 100 })),
);
let runtime = Rc::new(DynRtNotebookRuntime::with(fn_source, FnKernel::new()));

// the path store adopts the shared runtime (Rc-shared, `runtime_rc()`)
let mut nb = JsonPathContentsService::with_shared_runtime(runtime.clone());
nb.register_ref("book-price", "$.store.book[*].price", fn_ref("normalize_price", entity_map! {}), SetMode::FailIfExists).unwrap();
nb.set_default(fn_ref("normalize_price", entity_map! {})); // the EXPLICIT default

// entry point 1: the contents service's use cases, executed through the shared runtime
let path = parse_path(&RegexPathTokenizer, "$.store.book[0].price");
let out = block_on(nb.run_at(&path, Some(&entity_map! { "value" => 5 }), false)).unwrap();
assert_eq!(out.get_i64("value"), Some(500));

// entry point 2: the default runtime's own pipeline — register the path store as a
// contents service; {scheme:"path", path:…} references route to it by scheme
runtime.contents_registry().register(Rc::new(nb));
let out = block_on(runtime.run_with_args(
    &entity_map! { REF_SCHEME => "path".to_string(), "path" => "$.store.book[1].price".to_string() },
    &entity_map! { "value" => 2 },
)).unwrap();
assert_eq!(out.get_i64("value"), Some(200));

// plain fn references still run on the same runtime (source fallback)
let out = block_on(runtime.run(&fn_ref("normalize_price", entity_map! { "value" => 3 }))).unwrap();
assert_eq!(out.get_i64("value"), Some(300));

// sources can be added to the shared runtime AFTER setup — the registry-like port
// methods take &self, so no rebuild; here the core inline-cell source:
runtime.register_source(Box::new(CellRefSource::new())).unwrap();
let cell = entity_map! {
    "metadata" => entity_map! {
        "dynrt" => entity_map! {
            "contract" => "fn".to_string(),
            "handler" => box_reflect(InlineHandler(Rc::from(handler(|_ctx, args| {
                Ok(entity_map! { "value" => args.get_i64("n").unwrap_or(0) * 10 })
            })))),
        }
    }
};
// a {scheme:"cell", cell:…} reference now resolves through the newly added source
let out = block_on(runtime.run_with_args(
    &entity_map! { REF_SCHEME => "cell".to_string(), "cell" => cell },
    &entity_map! { "n" => 7 },
)).unwrap();
assert_eq!(out.get_i64("value"), Some(70));

// a path with no pattern match falls back to the explicit default only when asked
let other = parse_path(&RegexPathTokenizer, "$.cart.total");
let mut nb2 = JsonPathContentsService::with_shared_runtime(runtime.clone());
nb2.set_default(fn_ref("normalize_price", entity_map! {}));
let out = block_on(nb2.run_at(&other, Some(&entity_map! { "value" => 2 }), true)).unwrap();
assert_eq!(out.get_i64("value"), Some(200));
```

## Custom setups

Each consumer defines its own rules for its jsonpath-notebook (a validator registry might mix callables and remotely-fetched scripts; a UI hook registry might want DOM capabilities from the `Context`). Build the one default runtime with your own ports — `DynRtNotebookRuntime::with(source, kernel)` / `with_contents(...)` — and hand it to `JsonPathContentsService::with_shared_runtime(runtime)` (or let `JsonPathContentsService::new(source, kernel)` create it for you); register extra ports on the shared runtime afterwards (`nb.runtime().register_source(...)` / `register_contents(...)` / `register_kernel(...)`). As a core `ContentsService` (id `"jsonpath"`, scheme `"path"`), the adapter can also be registered into ANY `DynRtNotebookRuntime` (`runtime.contents_registry().register(Rc::new(nb))` or `register_contents(Box::new(nb))` + `set_default_contents("jsonpath")`), so the runtime's own run pipeline resolves `{scheme: "path", path: …}` references through it — the example above shows both entry points on one shared runtime.
