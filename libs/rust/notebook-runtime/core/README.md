# dyn-rt-notebook-runtime

The dyn-rt **notebook-runtime module** (ADR 0011): the execution runtime for nbformat v4 notebooks over the dynamic layer. dyn-rt = dynamic runtime — dynamic data shape (`reflect`) plus dynamic code execution (this module).

## What a notebook runtime is

- **Substrate**: nbformat v4 documents — JSON at the file boundary (validated against the official nbformat v4 JSON Schema by `NotebookFileStoreSource`, behind the `file-store` feature), open `EntityMap`s in memory. Cells are the execution unit; a cell's kind is data (`metadata.dynrt.contract`): `script` cells carry source text for a foreign runtime, `callable` cells use the notebook-metadata extension (`metadata.dynrt.fn` + `args`) for same-program execution — like notebook magics.
- **Ports** (domain, `#[async_trait(?Send)]` — no executor dependency, dyn-compatible):
  - `SourceService` — the notebook store: resolves an opaque reference (`{notebook, cell}`, `{fn, args}`, a URL, …) into a resolved cell entity, from any source (local files, remote, in-memory). Sources OWN the cells.
  - `ContentsService` — the CURATED content store (ADR 0011 amendment 18): `retrieve(reference)` resolves the curated reference (e.g. score a JSONPath pattern) and proxies the fetch to the source that owns the cell; optional `save`/`delete`/`list` (default `NotImplemented`) make it a managing store (jsonpath path→reference store, the fn slug registry). The default runtime implements this port as the ROUTER over the registered contents services, falling back to the sources.
  - `Kernel` — the LEAF executor: `prepare(cell)` readies the cell (records the kernel id at `metadata.dynrt.kernel`), `execute(cell, ctx)` runs it and returns the result entity, `execute_events` streams.
  - `KernelDispatcher` — the kernel-side PROXY/REGISTRY (split from `Kernel`, amendment 19): `prepare(cell)` **resolves** the concrete kernel for the cell from its registry (records the resolved `id()` at `metadata.dynrt.kernel`; `NotFound` = no kernel serves this cell) and provides the accompanying `Context`; `execute(cell, ctx)` delegates to the resolved kernel. The default searchable implementation is the `KernelRegistry` adapter.
  - `Context` — the dispatcher-provided execution environment: capability lookup `get(key, args)`; reserved `dynrt:*` keys are framework lineage (`dynrt:dispatcher.*`), everything else is a host capability. A miss is an explicit `capability_not_found` error, never a silent default.
  - `NotebookCellExecutor` — what executes exactly ONE located cell: `prepare_cell` (cheap resolution check) / `execute_cell`. Every `KernelDispatcher` is one (blanket impl), but a provider may return a custom executor instead. Its failures are the distinct `NotebookCellExecutorError`.
  - `NotebookRuntime` — the PROVIDER port: an adapter that provides a runtime by exposing references to the ports — `source()`, `contents()`, `dispatcher()`, `cell_executor()` — plus `set_source`/`set_contents`/`set_dispatcher`/`set_cell_executor` and the registry methods `register_source`/`register_contents`/`register_kernel` (+ `unregister_*`/`list_*`/`set_default_*`). Default `run(reference)` = `contents().retrieve(reference)` (curated contents first, source fallback) → `cell_executor.execute_cell` (exactly ONE cell per call); `prepare(reference)` alone is the cheap executability check (a notebook UI can show "runnable" without executing); `run_with_args` embeds args. The reference composition is the `DynRtNotebookRuntime` adapter (`adapters::runtimes`) — there is no application layer.

## Where notebook features live (adapter layer, by design)

The core is a stable protocol; providers customize the experience (hexagonal). Hooks (`dynrt:hooks` begin/output/end), run info + lineage (`dynrt:cell`, `dynrt:run`, `dynrt:dispatcher.*`), DAG continuation (a dispatcher drives next cells via `execute_cell` underneath a single `run`), budgets/metering, streaming outputs, and the script-vs-callable semantics are all ADAPTER policy — the runtime has no concept of them. Wire JSON (de)serialization is an adapter concern too (`adapters::nbformat`, behind `file-store`).

## Concurrency model

The ports use `#[async_trait(?Send)]`: their futures are deliberately **not `Send`**, because entity values are `Box<dyn Reflect>` and `Reflect` intentionally allows non-`Send` values (e.g. `RefCell` inside a struct). So one cell's execution is single-threaded, driven by the std-only `block_on` (or any single-threaded executor in a host); the core has no executor dependency.

Highly concurrent multi-threaded execution is an ADAPTER concern, with two expected angles:

- **Fan-out across cells (works today)**: each `run` / `execute_cell` future is independent — drive many of them on separate OS threads via `std::thread::scope` (scoped threads may borrow `!Send` data) or a worker pool where each worker owns a single-task driver. Parallelism at cell granularity; single-threaded within a cell. A `ParallelNotebookRuntime` adapter is planned alongside the boa/rust notebook runtime setup.
- **Send futures (opt-in feature, later)**: if a host ever needs to spawn a single run future (e.g. `tokio::spawn`), add a `send` feature with `#[async_trait]` (Send futures) and entities constrained to `Box<dyn Reflect + Send + Sync>` (a Send-bounded entity map type) — or GAT-based ports generic over their futures. Deliberately NOT done now: it would tax every consumer with a `Send + Sync` bound the core does not need.

## Use cases

Notebook UIs (play one cell = one `run`; play all = loop `run`; the UI's dispatcher adapter keeps the notebook object with executions/outputs) · job/workflow systems (one `run` triggers a DAG underneath) · polyglot runtimes (route on port `id()`s + the `source`/`dispatcher` reference keys + `metadata.dynrt.kernel` hints — mix JS/Python/Rust-script kernels and in-program rust functions in one runtime) · in-program function/hook systems (the `dyn-rt-rust-fn` crate below — e.g. schema validators/converters, metadatamodel hooks, UI event handlers like `on:input`, custom charts) · game modding · remote execution (source fetches, dispatcher executes in a VM).

## Building a custom runtime

Implement the ports, then either compose them with the reference adapter or implement the provider port yourself (full worked example in `docs/examples/rust/notebook-runtime.md`):

1. `SourceService`: `id()` + `retrieve(reference) -> Result<EntityMap, SourceError>`.
2. `Kernel`: `id()` + `context()` / `prepare(cell)` / `execute(cell, ctx)` (+ `execute_events` for streaming). Wrap it in the default `KernelRegistry` (a `KernelDispatcher`) — or implement the dispatcher port yourself for a custom proxy.
3. Optional `Context` impl for host capabilities — start from `MapContext`, layer framework keys with `OverlayContext`, wrap host objects in `Native`.
4. Errors: the base enums are `#[non_exhaustive]`; box your own adapter error enum into `Adapter(Box<dyn Error>)` (downcast via `Error::source()`). The layers have distinct error enums: `SourceError`, `KernelDispatcherError`, `NotebookCellExecutorError`, `NotebookRuntimeError`.
5. Compose: `DynRtNotebookRuntime::new(source, dispatcher)` gives you a `NotebookRuntime` provider — `run(&reference)` / `prepare(&reference)`. Or `impl NotebookRuntime` yourself and return your own `&dyn NotebookCellExecutor` from `cell_executor()` (the `set_*` methods let callers override any of the three ports later).

## The fn backend (in-program Rust functions, crate `dyn-rt-rust-fn`)

The `dyn-rt-rust-fn` crate (ADR 0011 amendment 12) ships `FnBackend`, which bundles a standalone `FnSource` + `FnKernel` (both public fields, so the default registry runtime can mix them with other ports). Features:

- a registry of callable handlers under one constant signature — `Handler::call(ctx, args) -> Result<EntityMap, KernelDispatcherError>`; `handler(closure)` wraps sync closures, custom structs `impl Handler` for async context lookups
- `register(slug, required_args, handler)`; references `{fn: slug, args: {...}}` resolve to callable cells; missing required arg → `FnError::MissingArg`; unknown slug → `NotFound`; script cells → explicit `unsupported_signature`, never a fallback
- `with_capability(key, value)` exposes host capabilities through the context (`dynrt:*` keys are reserved for framework answers)
- drives `dynrt:hooks` itself around every handler call (begin → handler → output(input) → end; an empty output result keeps the original)
- id `"fn"`, descriptor `{id, kind: "dispatcher", contracts: ["callable"], languages: ["rust"]}` via `dynrt:dispatcher.descriptor`

```rust
use dyn_rt_notebook_runtime::adapters::block_on::block_on;
use dyn_rt_notebook_runtime::adapters::runtimes::{DynRtNotebookRuntime, fn_ref, handler};
use dyn_rt_notebook_runtime::{NotebookRuntime, entity_map};
use dyn_rt_rust_fn::{FnKernel, FnSource};

// the fn backend ships only leaf adapters; the ONE default runtime coordinates
let source = FnSource::new().register("add", &["a", "b"], handler(|_ctx, args| {
    Ok(entity_map! { "value" => args.get_i64("a").unwrap_or(0) + args.get_i64("b").unwrap_or(0) })
}));
let runtime = DynRtNotebookRuntime::with_contents(source.clone(), source, FnKernel::new());
// (dyn_rt_rust_fn::FnBackend::into_runtime() is the shortcut for this wiring)

let result = block_on(runtime.run(&fn_ref("add", entity_map! { "a" => 1i64, "b" => 2i64 }))).unwrap();
assert_eq!(result.get_i64("value"), Some(3));
```

More examples (custom runtime, capabilities, hooks, errors, `.ipynb` file store): `docs/examples/rust/notebook-runtime.md`.

Layout: `src/domain/` (entity map, port traits organized by port — `SourceService`/`ContentsService` (retrieval side), `Kernel`/`KernelDispatcher` (execution side), `Context`/`NotebookCellExecutor`/`NotebookRuntime` — wire-contract keys, extensible base errors), `src/adapters/` organized by port — `sources/` (`CellRefSource` inline-cell source, `SourceRegistry` the default searchable source registry, `SharedSource`, notebook-file-store behind `file-store`), `contents/` (`ContentsRegistry` the default searchable contents registry with source fallback, `ProxyContents` the dumb default), `dispatchers/` (`KernelRegistry` the default searchable kernel registry), `contexts/` (map, overlay), `runtimes/` (`DynRtNotebookRuntime` — the ONE default runtime, composing the three registries; `SharedKernel`/`SharedDispatcher` share one instance across registries; the testkit mocks) — plus flat helpers (`nbformat`, `hooks`, `keys`, `hints`, `kind`, `run`, `block_on`). The fn source/kernel live in the `dyn-rt-rust-fn` crate. No application layer: the ports' default methods carry the one-cell pipeline.

Part of [dyn-rt](https://github.com/rogonion/dyn-rt). License: MIT (see LICENSE at the repo root).

## Streaming / channels

The one-cell pipeline returns a single result entity, and streaming layers on top as events (ADR 0011 amendment 10): `domain/ports/channel.rs` defines `OutputEvent` (`Stream` / `Result` / `Error`) and the `EventSink` port; every port has a PROVIDED streaming method that emits a single `Result` by default — `KernelDispatcher::execute_events`, `NotebookCellExecutor::execute_cell_events`, `NotebookRuntime::run_events(reference, sink)`. Sinks live in `adapters/sinks/` (`CollectSink`, `BroadcastSink` with subscribe/unsubscribe). The fn kernel overrides `execute_events` to stream a handler result's `outputs` array before the final result. A wrapper server around this runtime can map the events onto jupyter iopub frames one-to-one later.

## The default registries + the one default runtime

ADR 0011 amendment 19 splits each side into a leaf port + a default searchable registry, mirroring the source/contents split:

- retrieval side: `SourceService` (leaf: owns cells, `retrieve`) + `ContentsService` (curates references, proxies to sources) — the default router is `ContentsRegistry`, and the default source router is `SourceRegistry` (insertion-ordered registry, `pick`: ordered `sources`/`contents` id hints, then `scheme`, `language`, ordered `tags`, ordered `capabilities`, then the default). `ProxyContents` is the dumb default contents (pure source proxy, CRUD `NotImplemented`) for setups without a curated contents.
- execution side: `Kernel` (leaf: `prepare`/`execute`/`execute_events` one cell) + `KernelDispatcher` (the proxy: resolves the cell to a kernel, stamps `metadata.dynrt.kernel`, delegates) — the default is `KernelRegistry` (same hint-based `pick` on the cell's `metadata.dynrt`).

`DynRtNotebookRuntime` (amendments 11/18/19) is the one default runtime: it COMPOSES the three registries (`sources()` / `contents_registry()` / `kernels()` accessors) and implements only `NotebookRuntime` — `source()`/`contents()`/`dispatcher()` return the registries, `run*` resolves via `contents()` (source fallback) and executes via the kernel registry. The `NotebookRuntime` port's `register_*` / `unregister_*` / `list_*` / `set_default_*` methods delegate to them (`NotImplemented` defaults for non-registry runtimes). All three registries register `Rc` handles (`register`/`register_default` take `Rc<dyn …>`, `register_boxed` takes a `Box`), so wrap a port in `Rc` once and register clones — O(1) handle bumps, and you keep a handle to the port; one instance can serve several registries (e.g. an fn source as both source and contents). The consuming conveniences `with(source, kernel)` / `with_contents(contents, source, kernel)` wrap their arguments in `Rc` for you. Resolved ids are stamped at `metadata.dynrt.source` / `.content` / `.kernel`; cells may also hint `metadata.dynrt.mode` (`execute` | `events`), and `NotebookRuntime::run_mode(reference, args, sink)` dispatches on it. Ports compose freely — a source can delegate to another source or a remote one, a kernel to another kernel or a remote server; backend crates (rust-fn) supply only leaf adapters.

## The fn backend is its own crate

The in-program Rust fn runtime lives in `dyn-rt-rust-fn` (`libs/rust/notebook-runtime/rust-fn`, facade feature `rust-fn` as `dyn_rt::rust_fn`): `FnSource`, `FnKernel`, `FnBackend`. This crate keeps only coordination — the ports, the default registry runtime `DynRtNotebookRuntime`, the testkit mocks, the sinks — plus the callable-cell contract vocabulary (`Handler`, `fn_ref`, `fn_inline`, `REF_FN`/`REF_ARGS`). Register the fn ports into the shared runtime via `DynRtNotebookRuntime::with(fn_source, fn_kernel)` or `register_source`/`register_kernel`.
