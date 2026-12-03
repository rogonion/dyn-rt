# dyn-rt-path-notebook

The dyn-rt **path-notebook module**: the standard for **path-keyed references** — a `PathRegistry<EntityMap>` (from `dyn-rt-path`) whose values are _references_ (`{scheme: "fn", fn, args}` / `{scheme: "cell", notebook?, cell}`), executed as `execute_request` frames through the jupyter-notebook-runtime server to a kernel (ADR 0013, amended by ADR 0018 amendment 3 — the old Locator/KernelDispatcher/NotebookRuntime in-process core is deleted). This is how the dyn-rt modules embed "notebook-backed hooks" at JSONPaths: schema validators/converters, metadatamodel field/group hooks, UI event handlers — anything that wants a path-keyed registry of executable references.

## The pieces

The module mirrors the jupyter-notebook-runtime **role split** (client / server / kernel), so the seam is explicit (ADR 0018 amendment 3):

- **Domain, by role** (`src/domain/`): `reference` — the shared, role-less vocabulary: an open `EntityMap` describing HOW to execute at a path (standard keys `scheme` (`"fn"` | `"cell"`), plus scheme props `fn` (fn-registry slug), `args` (default args), `notebook`/`cell` (cell id, resolved by the server via `content.cell_id` → `cell_by_id` in the stored document)) and the `PathNotebookError` enum; `client` — the `ReferenceExecutor` port, executes ONE reference as a frame round trip (`Result<EntityMap, PathNotebookError>`); `server` — the `PathNotebookRegistry` port: `registry()` + `executor()` plus default use cases: `references_at(path)` (ALL pattern matches, best score first — the try-all walk order), `reference_at(path)` (best match), `run_at(path, args, include_default)` (execute the best match through the executor; `include_default` triggers the explicit `default_reference()` slot when no pattern matches, else `PathNotebookError::NotFound`); `kernel` — `reference_request`, the reference → `execute_request` frame mapping the kernel answers. No application layer: the defaults live on the ports. Note: a root-level `$`/`$[*]` pattern is just the least specific pattern — never "the default"; a default is always the explicit slot (`set_default` on the composed adapter) triggered by a flag.
- **Adapters, by role** (`src/adapters/`): `client/` — the executor seam, two doors: `ChannelReferenceExecutor` (`channel`, REMOTE: turns a reference into an `execute_request` via `domain::kernel::reference_request` (`metadata.dynrt {fn, args}` for fn refs, `content.cell_id` for cell refs), sends it over any client channel (in-program direct, or over a `ComposedServer`), reads the result from the correlated `execute_reply`'s `dynrt.result`) and `LocalReferenceExecutor` (`local`, LOCAL: `fn` references invoked as direct in-process `FnRegistry::invoke_fn` calls — no frames, no server; cell refs are server-side and error locally); `server/` — `ComposedPathNotebookRuntime` (`composed`), the ready-made wiring: registry + executor (`with_channel` remote / `with_local` local) + explicit default slot.

Matching is the path module's lineage scoring: exact paths first, then wildcards, then recursive descent, then root-level (least specific) — so a registry entry at `$.store.book[*].price` beats one at `$..price`. The "default" is NOT a `$` pattern: set it explicitly with `set_default(...)` and trigger it with `run_at(path, args, /* include_default = */ true)` only when no pattern matches.

## Example

```rust
use std::rc::Rc;
use dyn_rt_jupyter_notebook_runtime::adapters::block_on::block_on;
// ... build a ComposedServer whose provisioner launches an FnKernelBackend with
// "normalize_price" registered via FnRegistry, connect a client channel ...
let executor = Rc::new(ChannelReferenceExecutor::new(channel, ctx));
let mut nb = ComposedPathNotebookRuntime::new(executor);
nb.register_ref(
    "book-price",
    "$.store.book[*].price",
    entity_map! { REFERENCE_SCHEME => "fn".to_string(), REF_FN => "normalize_price".to_string() },
    SetMode::FailIfExists,
).unwrap();
nb.set_default(entity_map! { REFERENCE_SCHEME => "fn".to_string(), REF_FN => "normalize_price".to_string() }); // the EXPLICIT default

// best pattern match for a concrete path wins; run_at executes it as a frame through the server
let path = parse_path(&RegexPathTokenizer, "$.store.book[0].price");
let out = block_on(nb.run_at(&path, Some(&entity_map! { "value" => 5 }), false)).unwrap();
assert_eq!(out.get_i64("value"), Some(500));

// a path with no pattern match falls back to the explicit default only when asked
let other = parse_path(&RegexPathTokenizer, "$.cart.total");
let out = block_on(nb.run_at(&other, Some(&entity_map! { "value" => 2 }), true)).unwrap();
assert_eq!(out.get_i64("value"), Some(200));
```

## Custom setups

Each consumer defines its own rules for its path-notebook (a validator registry might mix fn slugs and cell references into a hooks notebook stored in the `ContentsService`; a UI hook registry might point at another kernel entirely). Pass your own `ReferenceExecutor` to `ComposedPathNotebookRuntime::new` — the port only requires `registry()` + `executor()`.
