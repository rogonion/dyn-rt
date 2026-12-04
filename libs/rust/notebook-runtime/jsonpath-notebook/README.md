# dyn-rt-jsonpath-notebook

The dyn-rt **jsonpath-notebook module**: the standard for **JSONPath-keyed locator references** — a `PathRegistry<EntityMap>` (from `dyn-rt-jsonpath`) whose values are _locator references_ (`{scheme, …props, locators?, kernels?}`), executed through a `NotebookRuntime` (ADR 0011). This is how the dyn-rt modules embed "notebook-backed hooks" at JSONPaths: schema validators/converters, metadatamodel field/group hooks, UI event handlers, custom chart/map drawers — anything that wants a path-keyed registry of executable references.

## The pieces

- **Reference** (domain, `reference`): an open `EntityMap` a `Locator` resolves into a cell. Standard keys: `scheme` (how to resolve), scheme-specific props (`fn`, `args`, `cell`, `uri`, …), and the OPTIONAL ordered routing hints `locators` / `kernels` (arrays of port `id()`s). Hints are stamped into the resolved cell (`metadata.dynrt.locators`/`kernels`) and the resolved ids are recorded (`metadata.dynrt.locator` / `.kernel`), so the routing choice tracks all the way to `execute`.
- **Reference constructors** (notebook-runtime `adapters::runtimes`): `fn_ref(slug, args)` — a wire-safe `{scheme:"fn", fn:"slug", args}`; `fn_inline(handler, args)` — carries the handler itself (`InlineHandler`), in-program only (never JSON-representable).
- **Port** (domain): `PathNotebookRegistry` — `registry()` + `runtime()` plus default use cases: `references_at(path)` (ALL pattern matches, best score first — the try-all walk order), `reference_at(path)` (best match), `run_at(path, args, include_default)` (locate + execute the best match; `include_default` triggers the explicit `default_reference()` slot when no pattern matches, else `LocatorError::NotFound`). No application layer: the defaults live on the port. Note: a root-level `$`/`$[*]` pattern is just the least specific pattern — it is never treated as "the default"; a default is always an explicit slot (`set_default` on the composed adapter) triggered by a flag.
- **Adapters**: `CellRefLocator` (`cell-ref`; serves `cell` inline-cell references and delegates `fn` to the `dyn-rt-rust-fn` crate's `FnLocator`), `ComposedPathNotebookRuntime` (the ready-made wiring: registry + the one default `ComposedNotebookRuntime`). path-notebook registers NO router of its own — hint routing (the `locators`/`kernels` arrays, then scheme, tags, capabilities, then the default) lives in notebook-runtime's `ComposedNotebookRuntime`, which the registry adapter holds and exposes via `runtime()` / `runtime_mut()`.

Matching is the jsonpath module's lineage scoring: exact paths first, then wildcards, then recursive descent, then root-level (least specific) — so a registry entry at `$.store.book[*].price` beats one at `$..price`. The "default" is NOT a `$` pattern: set it explicitly with `set_default(...)` and trigger it with `run_at(path, args, /* include_default = */ true)` only when no pattern matches.

## Example

```rust
use dyn_rt_rust_fn::FnLocator;
use dyn_rt_notebook_runtime::adapters::block_on::block_on;
use dyn_rt_notebook_runtime::adapters::runtimes::{fn_ref, handler};
use dyn_rt_notebook_runtime::entity_map;
use dyn_rt_jsonpath::{RegexPathTokenizer, SetMode, parse_path};
use dyn_rt_jsonpath_notebook::{ComposedPathNotebookRuntime, PathNotebookRegistry};

let kernel = FnLocator::new().register(
    "normalize_price",
    &["value"],
    handler(|_ctx, args| Ok(entity_map! { "value" => args.get_i64("value").unwrap_or(0) * 100 })),
);
let mut nb = ComposedPathNotebookRuntime::with_fn(kernel);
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

Each consumer defines its own rules for its jsonpath-notebook (a validator registry might mix callables and remotely-fetched scripts; a UI hook registry might want DOM capabilities from the `Context`). Pass your own `Locator`/`KernelDispatcher` to `ComposedPathNotebookRuntime::new`, or register extra ports on the shared runtime afterwards (`nb.runtime_mut().register_locator(...)` / `register_kernel(...)`) — the port only requires `registry()` + `runtime()`.
