# dyn-rt-jsonpath-notebook

The dyn-rt **jsonpath-notebook module**: the **JSONPath-keyed contents service** — a `PathRegistry<EntityMap>` (from `dyn-rt-jsonpath`) whose values are _source references_ (`{scheme, …props, sources?, content?, kernels?}`), retrieved + executed through a `NotebookRuntime` (ADR 0011, ADR 0013). This is how the dyn-rt modules embed "notebook-backed hooks" at JSONPaths: schema validators/converters, metadatamodel field/group hooks, UI event handlers, custom chart/map drawers — anything that wants a path-keyed registry of executable references.

## The pieces

- **Reference** (domain, `reference`): an open `EntityMap` a `SourceService` resolves into a cell. Standard keys: `scheme` (how to resolve), scheme-specific props (`fn`, `args`, `cell`, `path`, `uri`, …), and the OPTIONAL ordered routing hints `sources` / `contents` / `kernels` (arrays of port `id()`s). Hints are stamped into the resolved cell (`metadata.dynrt.sources`/`contents`/`kernels`) and the resolved ids are recorded (`metadata.dynrt.source` / `.content` / `.kernel`), so the routing choice tracks all the way to `execute`.
- **Reference constructors** (notebook-runtime `adapters::runtimes`): `fn_ref(slug, args)` — a wire-safe `{scheme:"fn", fn:"slug", args}`; `fn_inline(handler, args)` — carries the handler itself (`InlineHandler`), in-program only (never JSON-representable).
- **Port** (domain): `PathContentsService` — EXTENDS the core notebook-runtime `ContentsService` port (ADR 0011 amendment 18 / ADR 0013 amendment 7). The core port gives `retrieve({path})` (score the store, proxy the winning reference to the runtime's contents/sources), `save`/`delete({path})`, `list()`; the path port adds `with_registry` / `with_registry_mut` (scoped access to the store) + `runtime()` plus default use cases: `references_at(path)` (ALL pattern matches, best score first — the try-all walk order), `reference_at(path)` (best match), `cell_at(path, include_default)` (retrieve the cell through `runtime().contents()`), `run_at(path, args, include_default)` (retrieve + execute the best match; `include_default` triggers the explicit `default_reference()` slot when no pattern matches, else `NotFound`). No application layer: the defaults live on the port. Note: a root-level `$`/`$[*]` pattern is just the least specific pattern — it is never treated as "the default"; a default is always an explicit slot (`set_default` on the composed adapter) triggered by a flag.
- **Adapters**: `ComposedPathContentsService` ONLY (the ready-made wiring: path store + the one default `ComposedNotebookRuntime`; it also implements the CORE `ContentsService` — id `"jsonpath"`, schemes `["path"]` — so it can be registered into any runtime via `register_contents`). jsonpath-notebook provides NO source, NO kernel, and NO router of its own — `new(source, kernel)` takes ANY `SourceService` + `Kernel` (e.g. the `dyn-rt-rust-fn` crate's `FnSource` + `FnKernel`, or a remote source + remote-execution kernel), and hint routing (the `sources`/`contents`/`kernels` arrays, then scheme, tags, capabilities, then the default) lives in notebook-runtime's default registries inside `ComposedNotebookRuntime`, which the contents adapter holds and exposes via `runtime()` (registry-like methods take `&self`; `runtime_rc()` gives the shared `Rc`).

Matching is the jsonpath module's lineage scoring: exact paths first, then wildcards, then recursive descent, then root-level (least specific) — so a registry entry at `$.store.book[*].price` beats one at `$..price`. The "default" is NOT a `$` pattern: set it explicitly with `set_default(...)` and trigger it with `run_at(path, args, /* include_default = */ true)` only when no pattern matches.

## Example

```rust
use dyn_rt_rust_fn::{FnKernel, FnSource};
use dyn_rt_notebook_runtime::adapters::block_on::block_on;
use dyn_rt_notebook_runtime::adapters::runtimes::{fn_ref, handler};
use dyn_rt_notebook_runtime::entity_map;
use dyn_rt_jsonpath::{RegexPathTokenizer, SetMode, parse_path};
use dyn_rt_jsonpath_notebook::{ComposedPathContentsService, PathContentsService};

let kernel = FnSource::new().register(
    "normalize_price",
    &["value"],
    handler(|_ctx, args| Ok(entity_map! { "value" => args.get_i64("value").unwrap_or(0) * 100 })),
);
let mut nb = ComposedPathContentsService::new(kernel, FnKernel::new());
nb.register_ref("book-price", "$.store.book[*].price", fn_ref("normalize_price", entity_map! {}), SetMode::FailIfExists).unwrap();
nb.set_default(fn_ref("normalize_price", entity_map! {})); // the EXPLICIT default

// best pattern match for a concrete path wins; run_at executes it through the runtime
let path = parse_path(&RegexPathTokenizer, "$.store.book[0].price");
let out = block_on(nb.run_at(&path, Some(&entity_map! { "value" => 5 }), false)).unwrap();
assert_eq!(out.get_i64("value"), Some(500));

// a path with no pattern match falls back to the explicit default only when asked
let other = parse_path(&RegexPathTokenizer, "$.cart.total");
let out = block_on(nb.run_at(&other, Some(&entity_map! { "value" => 2 }), true)).unwrap();
assert_eq!(out.get_i64("value"), Some(200));
```

## Custom setups

Each consumer defines its own rules for its jsonpath-notebook (a validator registry might mix callables and remotely-fetched scripts; a UI hook registry might want DOM capabilities from the `Context`). Pass your own `SourceService`/`KernelDispatcher` to `ComposedPathContentsService::new`, or register extra ports on the shared runtime afterwards (`nb.runtime().register_source(...)` / `register_contents(...)` / `register_kernel(...)`). As a core `ContentsService`, the adapter can also be registered into ANY `ComposedNotebookRuntime` (`register_contents(Box::new(nb))` + `set_default_contents("jsonpath")`), so the runtime's own run pipeline resolves `{path: …}` references through it.
