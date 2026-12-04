# ADR 0013 — path-notebook module: path-keyed locator references over a notebook runtime

- Status: accepted
- Date: 2026-11-28
- Amends: ADR 0002 (layering), ADR 0007 (module org), ADR 0009 (test org), ADR 0011 (notebook-runtime ports), ADR 0012 (PathRegistry/LineageIndex)

## Context

Several dyn-rt consumers need "a registry of executable things keyed by
JSONPath": schema validators/converters per field/group, metadatamodel
hooks, UI event handlers (`on:input`, custom chart drawers), etc. The
notebook-runtime (ADR 0011) already standardizes how anything is EXECUTED
(`Locator` resolves a reference → cell, `KernelDispatcher` prepares +
executes it, `NotebookRuntime` is the provider). What was missing is the
standard for "which reference lives at which path" and how routing picks the
ports.

## Decision

- **New module `path-notebook`** — crate `dyn-rt-jsonpath-notebook`, façade feature
  `path-notebook` / `dyn_rt::jsonpath_notebook`. Deps point inward:
  `path` + `reflect` + `notebook-runtime`. Hexagon inside; the port's use cases
  are default methods on the port (no application layer).
- **A reference is the registry VALUE** (`PathRegistry<EntityMap>`): an open
  entity `{scheme, …props, locators?, kernels?}` — NOT a notebook object.
  `scheme` says how to resolve; scheme props carry the payload (`fn` slug,
  `args`, inline `cell`, `uri`, …); the OPTIONAL ordered hint arrays
  `locators`/`kernels` name preferred port `id()`s. Hints are stamped into the
  resolved cell (`metadata.dynrt.locators`/`kernels`) and the resolved ids are
  recorded (`metadata.dynrt.locator`/`kernel`), so the routing choice tracks
  all the way to `execute`.
- **The `fn` prop has two forms**: a string slug (wire-safe; looked up in the
  kernel's fn registry at execute time) or an inline handler payload
  (`InlineHandler`, in-program only — never JSON-representable, errors at the
  wire boundary). Constructors `fn_ref(slug, args)` / `fn_inline(handler, args)`.
- **Port `PathNotebookRegistry`** (domain, `#[async_trait(?Send)]`):
  `registry()` + `runtime()` + default use cases `references_at(path)` (ALL
  pattern matches, score-ordered best first — the try-all walk order),
  `reference_at(path)` (best match), `run_at(path, args, include_default)`
  (locate + execute the best match; when no pattern matches, `include_default`
  triggers the EXPLICIT `default_reference()` slot, else `LocatorError::NotFound`).
- **No implicit default from `$`/`*`** (amends the earlier shorthand): a
  root-level pattern is just the least specific pattern (ADR 0012 tier 3). The
  default is an explicit slot on the implementation (`set_default` on the
  composed adapter, `default_reference()` on the port) triggered only by the
  flag — the module itself, and each custom converter/validator registry, own
  their defaults explicitly.
- **Adapters**: `CellRefLocator` (`cell-ref`; serves the `cell` scheme inline
  and delegates `fn` to the notebook-runtime `FnLocator`, stamping hints),
  `PolyglotLocator` / `PolyglotKernelDispatcher` (`polyglot`; route on the hint
  arrays, then scheme matching against the ports' `descriptor()` `schemes` /
  `contracts`, then a default; unknown `metadata.dynrt.kernel` hint = explicit
  `NotFound`, never a silent fallback), and `ComposedPathNotebookRuntime`
  (registry + `DynRtNotebookRuntime`; `with_fn_kernel` wires the common
  in-program setup; `register_ref` = `register_path` into the registry).
- **Ports gained a default `descriptor() -> EntityMap`** (`Locator`,
  `KernelDispatcher` in notebook-runtime; standard `DESC_*` keys `id`/`kind`/
  `schemes`/`contracts`/`languages`) so polyglot scheme routing and
  introspection work through the trait, not inherent methods.
- Each consumer defines its OWN rules for its path-notebook (a validator
  registry may mix callables and remotely-fetched scripts; a UI registry may
  want DOM capabilities from the `Context`): pass custom ports to
  `ComposedPathNotebookRuntime::new` or register extra ports on the polyglot
  adapters. The polyglot pair is the seed of a future fully polyglot runtime
  (JS/Python/Rust-script kernels + in-program fns in one runtime).

## Consequences

- The schema module's converter/validator registries (next change, expected
  2.x) are `PathNotebookRegistry`-style consumers: entries keyed by path
  patterns, executed through a notebook runtime; the static collection walk
  is preserved and only the per-node dispatch goes through the registry.
- The future signal/reactivity engine subscribes by canonical path patterns via
  the same registry/index (separate layer, not part of this module).

## Amendment 2 (same day) — domain/adapters organized by port

`src/domain/reference.rs` splits into `reference.rs` (the shared reference vocabulary) and `registry.rs` (the single `PathNotebookRegistry` port). Adapters group by the port they implement: `adapters/locators/cell_ref.rs` (`Locator` port), `adapters/registry/composed.rs` (`PathNotebookRegistry` port), and `adapters/polyglot.rs` stays at the root — a cross-port router implementing notebook-runtime's `Locator` AND `KernelDispatcher` in one file (the two routers share the hint-stamping helpers). All names stay flat re-exported. Tests mirror the folders.

## Amendment 3 (same day) — streaming through the registry

`PathNotebookRegistry` gains a provided `run_at_events(path, args, include_default, sink)` — identical resolution to `run_at` (shared `resolve_reference` helper), but the execution streams `OutputEvent`s into the sink via `NotebookRuntime::run_events` / `run_with_args_events` (ADR 0011 amendment 10). `PolyglotKernelDispatcher` overrides `execute_events` to delegate to the resolved sub-dispatcher, so the fn kernel's streaming override is honored through the polyglot router.

## Amendment 4 (same day) — polyglot router adapters removed; fn backend in `dyn-rt-rust-fn`

The `adapters/polyglot.rs` routers (`PolyglotLocator`/`PolyglotKernelDispatcher`) and their test suite are deleted: since ADR 0011 amendment 11 the hint routing (ordered `locators`/`kernels` id arrays, then `scheme`/`language`/`tags`/`capabilities`, then the default) lives in notebook-runtime's one default runtime, `DynRtNotebookRuntime`, which `ComposedPathNotebookRuntime` holds and exposes via `runtime()`/`runtime_mut()`. The module now ships exactly two adapters, one per port it implements: `locators/cell_ref.rs` (`CellRefLocator`) and `registry/composed.rs` (`ComposedPathNotebookRuntime`); `with_fn_kernel` is `DynRtNotebookRuntime::with(CellRefLocator::new(), fn_kernel)`. The fn locator/kernel/runtime moved to the `dyn-rt-rust-fn` crate (ADR 0011 amendment 12); to share one `FnKernel` between several registries, register a `SharedDispatcher` (ADR 0011 amendment 13) — this is what schema's `DynRtSchemaRuntime::with_fn_kernel` does for its validator and converter registries.

## Amendment 5 (same day) — crate renamed to `dyn-rt-jsonpath-notebook`

The module moves to `libs/rust/notebook-runtime/jsonpath-notebook` and is renamed `dyn-rt-jsonpath-notebook` (facade feature `jsonpath-notebook`, module `dyn_rt::jsonpath_notebook`; ADR 0011 amendment 14): "path-notebook" was not descriptive next to "jsonpath" — the registry keys are JSONPath patterns. `docs/examples/rust/path-notebook.md` is now `docs/examples/rust/jsonpath-notebook.md`. Whether the `path` module itself becomes `dyn-rt-jsonpath` is left open (it would ripple through every module's facade path).

## Amendment 6 (same day) — `PathNotebookRegistry` reframed as the `ContentsService` port

The port is renamed `ContentsService` (`domain/registry.rs`): the path-keyed CONTENTS SERVICE — a `PathRegistry<EntityMap>` of source references (the "contents", keyed by JSONPath patterns) plus the notebook runtime, with CRUD on the store (`register_ref` / remove via `registry_mut()` / `set_default`) and default use cases on the port: `references_at` / `reference_at` (reads), the NEW `cell_at(path, include_default)` (resolve best-match reference, then retrieve the cell through `NotebookRuntime::source().retrieve(…)` — the contents-service read), and `run_at` / `run_at_events` (retrieve + execute). The adapter is `ComposedContentsService` (was `ComposedPathNotebookRuntime`); `CellRefLocator` → `CellRefSource`. Execution flow: `contents.cell_at(path)` → reference → source.retrieve(reference) → cell → dispatcher.execute(cell). Core's `Locator` → `SourceService` rename is ADR 0011 amendment 17.

## Amendment 7 (same day) — the port extends the CORE `ContentsService`; the adapter is `JsonPathContentsService`

With ADR 0011 amendment 18 the core notebook-runtime gained its own `ContentsService` port (curated store of references that proxies fetch-by-reference to the sources). The jsonpath-notebook port is now `PathContentsService`, which EXTENDS the core port (`pub trait PathContentsService: CoreContentsService`), and the adapter is renamed `JsonPathContentsService`:

- Core-port impl (id `"jsonpath"`, descriptor `kind: "contents"`, schemes `["path"]`): `retrieve({path: "$.x"})` parses + scores the curated path store (`resolve_reference`) and proxies the winning stored reference to `runtime().contents().retrieve(…)` (which falls back to the sources — the fn source owns the fn cells); any other reference proxies straight through. `save({path}, reference)` / `delete({path})` manage path entries (entry matched by canonical pattern, `save` names entries by their pattern), `list()` lists them as `{id: name, path: canonical}`. The store sits behind a `RefCell` so the core port's `&self` CRUD works; `register_ref(&self, …)` is `&self` for the same reason.
- Path-port methods: `with_registry` / `with_registry_mut` (closure access to the `JsonPathRegistry<EntityMap>` — the port returns trait objects, so direct `&`/`&mut` accessors are not dyn-compatible), `references_at` / `reference_at` now return OWNED entries, `resolve_reference` returns an owned `EntityMap`, `cell_at` resolves the reference then fetches the cell through `runtime().contents().retrieve(…)` (the run pipeline in core now goes through contents too).
- Because it implements the core port, a `JsonPathContentsService` can be registered into ANY `DynRtNotebookRuntime` (`register_contents` / `set_default_contents("jsonpath")`), and the runtime's run pipeline then resolves `{path: …}` references through it with source fallback — pinned by `tests/adapters/registry/contents.rs`.
- Schema's `SchemaProvider` registries are `Box<dyn PathContentsService>` and drive execution through `registry.runtime().run_with_args(…)`; since that pipeline now routes through contents, validator/converter entries stored as path→reference resolve exactly like direct fn references.

## Amendment 8 (same day) — contents-only module; `registry` files renamed to `contents`; no fn knowledge in code

With ADR 0011 amendment 19 (Kernel/KernelDispatcher split + default registries), jsonpath-notebook's role is exactly ONE port: the contents service. The `with_fn`/`with_fn_ports` convenience constructors — which hard-coded a `dyn-rt-rust-fn` `FnSource`/`FnKernel` into this crate — are deleted, and `dyn-rt-rust-fn` moves to dev-dependencies: `JsonPathContentsService::new(source, kernel)` accepts ANY `SourceService` + `Kernel` (fn, remote, in-memory), so a remote source requires no change to this module's code. The crate's own `CellRefSource` adapter is deleted (moved to core, serving only the `cell` scheme). Files renamed to match the port: `src/domain/registry.rs` → `contents.rs`, `src/adapters/registry/composed.rs` → `contents/composed.rs`, tests mirror (`tests/domain/contents.rs`, `tests/adapters/contents/{composed,core_contents}.rs`). Callers wire the fn backend themselves, e.g. `JsonPathContentsService::new(fn_source, FnKernel::new())`.

## Amendment 9 (same day) — `ComposedPathContentsService` renamed `JsonPathContentsService`

The adapter drops the `Composed*` qualifier: `ComposedPathContentsService` → `JsonPathContentsService`, with the file/module renamed along (`adapters/contents/composed.rs` → `adapters/contents/jsonpath_contents.rs`, tests mirror). Earlier amendment texts above keep the names as they were at the time of writing (`ComposedPathNotebookRuntime`, `ComposedContentsService` are intermediate names, superseded by `JsonPathContentsService`). See ADR 0011 amendment 21 for the full rename map.
