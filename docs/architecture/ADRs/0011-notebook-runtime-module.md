# ADR 0011 — notebook-runtime module: the execution runtime for nbformat notebooks over the dynamic layer

- Status: proposed (refines the draft spec in `.tmp/runner-module-...md`)
- Date: 2026-11-26
- Amends: ADR 0002 (layering), ADR 0004 (fixtures), ADR 0007 (module org), ADR 0010 (terminology)

## Context

The draft runner spec proposes an execution substrate: a `Runner` composing
ports over a kernel output stream, walking `locate → execute → post`.
Documents are nbformat v4 notebooks with dyn-rt config namespaced
under `metadata.dynrt`. This ADR records the decisions settled while reviewing
that draft, so the spec and the repo's ADRs agree.

## Decision

- **Module name: `runner`.** Crate `dyn-rt-runner`, npm `@dyn-rt/runner`,
  façade feature `runner` / `dyn_rt::runner`. The `Runner` is the reusable
  core (the schema module will later consume the `callable` model);
  nbformat notebooks are one locator adapter (`NotebookFileStoreLocator`), not the
  module's identity. The module slots in **after** the existing modules —
  it is standalone (no imports from shape/schema modules), so build order is
  free; `path|reflect|shared|schema|manipulation|metadatamodel → runner`.
- **Ports (domain, std-only):** exactly two — `Locator`, `Kernel` (with its
  `OutputStream`) — each with its own closed error enum; `RunnerError` wraps
  them plus `CallbackError` (the hooks' error). There is deliberately **no
  finder port, no separate connection, and no PostHandler port**: each
  `Kernel` model method resolves the concrete kernel for the cell as the
  first step of execution (hint → language → default), so whoever implements
  `Kernel` is the registry implicitly. Async via **boxed futures**
  (`BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + 'a>>`) — **no
  `async-trait` dependency, no executor dependency**, every trait stays
  dyn-compatible. The futures are NOT `Send`: entity values are plain
  `Box<dyn Reflect>` and `Reflect` deliberately allows non-`Send` values
  (e.g. `RefCell`), so the runner is single-task (a `Send` variant can come
  later as an adapter). No `serde`/`regex` in domain or application
  (ADR 0002/0016) — JSON values are `serde_json::Value` via reflect's `serde-json` adapter; serde only in adapters.
- **Execution models (the kernel signature family):** the `Kernel` port has
  one method per model, named after the
  [`ExecutionKind`](libs/rust/runner/src/domain/run.rs) variants (names chosen
  to be non-reserved in every target language):
  - `script` (`ExecutionKind::Script`) — foreign context: the cell's source
    is code text (string or list of strings per nbformat) executed in a
    runtime different from the host (python/node/wasm/… on a rust host);
    returns `KernelExecution { descriptor, stream }`.
  - `callable` (`ExecutionKind::Callable`) — same program: empty source,
    metadata defines a function id/slug + expected args; returns the result
    entity (`Ok` empty = returns nothing, `Err` = error return, empty args
    entity = no args).
    Unimplemented models return `KernelError::UnsupportedSignature` — never a
    silent fallback. `ExecutionKind::of(cell)` reads the resolved cell's
    `entry.contract` (`"fn"` ⇒ Callable, else Script).
- **Hooks = the collapsed post-handler, in APPLICATION not in the ports:** no
  `PostHandler` port; the port traits stay pure (`script`/`callable` take
  only cell + args). `application::hooks` defines `Hook` / `HookFn` / `Hooks`
  — an insertion-ordered map of hook key → hook, where a
  `Hook::call(Option<&EntityMap>) -> Result<Option<EntityMap>, CallbackError>`
  covers the four forms (in→out, in→void, void→out, void→void). Reserved
  keys `begin` (once, no input), `output` (per output item, input = the
  item), `end` (once, no input); custom keys are adapter-interpreted. The
  RUNNER drives the hooks around the model call (`run(reference, args,
hooks)`): begin → model call (draining the script stream through the
  output hook when one is present) → end. Hook failures surface as
  `RunnerError::Callback`. Adapters embedding their own walker can drive the
  same hook types themselves.
- **Dumb core:** the `Runner` is a pure middleman: `locate → dispatch on the
cell's execution kind → call the matching model method`, returning
  `RunOutput::{Stream, Result}`. It tracks NOTHING (no `RunContext`, no
  budgets, no artifacts). Loop policy (directive following, grants, artifact
  collection, depth budgets) lives in notebook-kind kernel adapters; result
  interpretation lives in the caller. Stateful adapter objects (testkit
  fakes, a future `BoaRunner`) keep their own history in interior mutability
  (`MockKernel::last_cell` / `hook_calls` / `hook_results` are the pattern).
  `Kernel::descriptor()` and `Kernel::last_cell()` (default `None`) let
  kernels expose identity and execution history the same way.
- **Entity = insertion-ordered open map of reflected values:**
  Rust `EntityMap(Vec<(String, Box<dyn Reflect>)>)` (insertion order,
  duplicate keys replace — same rule as `Value::Object`); TS
  `Record<string, unknown>`. **Ordering rule: insertion order**, chosen so
  Rust matches TS objects (string keys are insertion-ordered) for
  byte-identical wire output and cross-language conformance fixtures
  (sorted `BTreeMap` was rejected: TS would have to sort on serialize too).
  Known core keys have optional thin view structs; everything else passes
  through (`additionalProperties: true` doctrine).
- **Unbounded values via a blanket opaque wrapper, not bare `Any` as the map
  type:** `reflect::Native(pub Arc<dyn Any + Send + Sync>)` implements base
  `Reflect` with kind `Unknown` (added to `adapters/unknown.rs`); clone via
  `Arc`, apply = replace the arc, identity via `TypeId`/captured
  `type_name::<T>()`, payload downcast via `Native::downcast_ref::<T>()`.
  Any
  `'static + Send + Sync` value (functions as fn pointers or
  `Arc<dyn Fn(..)>`, handles, connections) can therefore enter an entity
  without implementing `Reflect` itself; values the core must _understand_
  implement the shape traits. Bare `Any` remains the downcast mechanism
  inside `Native`.
- **Two-boundary nbformat rule:** at the **file boundary** (load/persist),
  documents are validated against the OFFICIAL nbformat v4 JSON Schema —
  checked in, versioned, `$ref`s intact, at
  `libs/schemas/nbformat/v4/nbformat.v4.schema.json` (upstream jupyter/nbformat
  commit pinned in `libs/schemas/nbformat/v4/nbformat.v4.schema.json.source`).
  The asset lives under `libs/schemas/` (NOT inside a language dir) so the
  Rust and TS ports share the exact same file; evaluation uses the
  `jsonschema` crate (TS: a JS JSON-Schema validator), imported only in the
  `adapters/nbformat` module behind the `file-store` feature (the locator
  reuses it). Schema-invalid `.ipynb` ⇒
  `LocatorError::InvalidNotebook`. The SAME validator also runs on in-memory
  reflected documents (`validate_notebook(&dyn Reflect)`): the doc is
  converted to JSON first, and non-JSON-representable values (e.g. `Native`
  payloads) are an explicit error — never silently dropped. In memory,
  entities are open and may hold any reflected value (especially
  `metadata.dynrt` props). Wire serialization is an adapter concern:
  representable values serialize as JSON; native values via adapter encoders
  or explicit placeholder refs (`{"kind":"dynrt.native","ref":"…"}`) —
  cross-boundary attempts surface as errors/guard notes, never silent.
- **Directives:** an output map (`NbOutput`) with `output_type`
  `display_data`/`execute_result` whose `data` mime-bundle contains the
  reserved key `application/vnd.dynrt.directive+json` carries
  `{kind:"invoke", notebook, cell, args, strategy}`. A directive is a
  request the **notebook-kind kernel adapter** interprets (it embeds its own
  walker and can locate and execute the target cell itself, applying its own
  strategy and depth budget); the base runner never looks at directive
  contents.
- **Reference adapters v1:** `NotebookFileStoreLocator`, `StaticKernelRegistry`
  (`rust-baked`/`ts-builtin` T0 native-symbol kernels, `ts-eval`),
  `ReferencePost`, `testkit` fakes. `ts-eval`: Node executes TS directly;
  browsers fall back to JS `eval` (CSP caveat documented; no embedded JS
  engine in v1).
- **Conformance fixtures per ADR 0004:** parity is by mirroring the same
  case tables in-code in each language; `.ipynb` fixtures are crate-local
  `testdata/` (tier 2), per-language copies — no shared JSON fixture files.
  Contract: same inputs → same `RunResult` JSON modulo `guard_notes` order.
- **Metadatamodel follow-up (recorded, not done now):** generalize
  `metadatamodel::core` accessors from `&MetadataModel` (= `Value`) to any
  `&dyn Reflect` map (`ReflectMap`), so model props can hold non-JSON values
  in-code; `Value` remains the wire/fixture form. Requires its own ADR
  amendment when scheduled.

## Consequences

- New module dirs `libs/rust/runner` + `libs/typescript/runner`, each
  `src/{domain,application,adapters}` (ADR 0007); façade gains feature
  `runner`; publish as `dyn-rt-runner` / `@dyn-rt/runner` at the next version
  bump (post-1.0.0). Inside `src/adapters/`, impls are organized by the port
  they implement — `locators/`, `runtimes/` (complete mock/real runner compositions), later `kernels/`, `post/` — one file per
  impl; everything else (e.g. `block_on`) stays flat. Tests mirror this:
  `tests/adapters/locators/…`.
- `reflect` gains the `Native` wrapper (small, additive).
- The `.tmp` draft spec should be updated to match (entity type, ordering,
  serde→Value, AFIT, module name) before implementation starts.

## Amendment — settled design after the runner refactor pass (2026-11-26)

The initial port (execution models `script`/`callable` as separate `Kernel`
methods, a `PostHandler` port, `RunOutput::Stream` with an `OutputStream`,
hooks passed as a `Runner::run` parameter, closed error enums) was refactored
to the following, each change driven by "the core is a dumb substrate; all
semantics live in adapters":

- **One execution method.** `Kernel::execute(cell) -> Result<EntityMap,
KernelError>` replaces the `script`/`callable` pair. The execution kind is
  data in the cell (`metadata.dynrt.contract`, read by
  `ExecutionKind::of`), so script vs callable semantics live purely in the
  adapter layer; an unserved kind is an explicit `unsupported_signature`
  adapter error, never a silent fallback. `OutputStream`/`KernelExecution`
  left the ports: since `execute` is async, the kernel consumes its own
  stream and returns one entity, key-aligned with nbformat outputs; an
  adapter that can stream signals it in the output's metadata and offers
  streaming through its own surface. `Runner::run` returns that entity.
- **`async_trait(?Send)` in domain ports.** Async fns in traits desugar to
  boxed futures (`BoxFuture`), keeping the traits dyn-compatible with no
  executor dependency. `?Send` because `Reflect` allows non-`Send` values.
  `async-trait` is a std-only-underneath helper crate, allowed in domain per
  ADR 0002 (amended).
- **Kernel-provided `Context` port.** `Context::get(key, args)` — capability
  must exist (miss = `capability_not_found`, explicit), `args` parameterizes
  the lookup (`dynrt:kernel.cell` with `{"id":…}`, `dom.element` with
  `{"selector":…}`). `Kernel::context()` (ambient, no cell) and
  `Kernel::next_context(cell)` (per-cell, threads lineage) are the only
  context-related port methods; `descriptor()`/`last_cell()` left the trait —
  they are context answers, not methods. The standardized key registry lives
  in `domain/keys.rs` (`dynrt:*` reserved prefix; `begin`/`output`/`end`
  hook keys); the runner's `ScopedContext` answers `dynrt:cell`/`dynrt:run`
  and delegates the rest, so framework keys can never be shadowed.
- **Hooks live in the context** under `dynrt:hooks` (an entity of
  callable-kind cells), not in a `run` parameter: `run(reference)` is the
  whole entry point. The runner executes hook cells through the same kernel
  (`begin` once before, `output` once with `args.input` = the result — empty
  result keeps the original, `end` once after), marking them with
  `metadata.dynrt.hook` so kernels exclude them from lineage.
- **Args fold into the cell**: `metadata.dynrt.args` (papermill-style
  parameterization); `Runner::run_with_args` embeds them on a clone.
- **The runner executes exactly ONE cell.** `run` = `locate → next_context →
hooks → execute`. DAG continuation, budgets, metering, guards are the
  kernel adapter's business underneath that single call, reusing the public
  `application::execute_cell(kernel, cell)` helper per next cell (this is
  how the testkit `MockKernel` drives its `flow` chain, and how a notebook UI
  or job-system adapter will work: one `Runner` instance, `run` per cell for
  play/play-all, or one `run` triggering a whole DAG).
- **Errors extend, not enumerate.** Base enums (`LocatorError`,
  `KernelError`, `CallbackError`, `RunnerError`) are `#[non_exhaustive]` with
  mechanical variants only; adapters box their own error enums into
  `Adapter(Box<dyn Error>)`, chained via `Error::source()` (the typical Rust
  extension mechanism). Standard adapter errors `UnsupportedSignature` /
  `CapabilityNotFound` are provided in domain for reuse (ADR 0002 amended).
- **Wire contract**: at the file boundary documents/outputs are validated
  against the official nbformat v4 schema and must be JSON-representable
  (`adapters::nbformat::{validate_notebook, reflect_to_json}` — a
  non-JSON-representable value, e.g. a `Native` payload, is an explicit
  error, never silently dropped; adapters encode exotic values explicitly,
  nbformat `data`-bundle style: mime + url/base64). In memory, entities stay
  open (`EntityMap` + `Native`).

## Amendment 2 — runner knows only prepare + execute (2026-11-26)

- **`Kernel::prepare(cell) -> PreparedCell { cell, context }` replaces
  `next_context`**: preparing the next cell for execution means the adapter
  may add/edit the input cell (default args, resolve `fn` slug/contract,
  normalize source) AND provides the accompanying context. `execute` now
  takes the context explicitly: `execute(&self, cell, ctx: &dyn Context)`.
- **The runner has no concept of hooks, run info, or execution kind.**
  `Runner::run` = `locate → prepare → execute(cell, prepared.context)`;
  `execute_cell` is the same two kernel calls, reused by adapters for DAG
  next cells. Hooks (`dynrt:hooks`) are driven by the kernel adapter around
  its own `execute` (helpers in `adapters::hooks`); run info (`dynrt:run`)
  is minted by the adapter (`adapters::run::RunInfo`); `ExecutionKind` moved
  to `adapters::kind`. Consequently `domain/keys.rs` moved to
  `adapters/keys.rs` — domain keeps only its own wire-contract keys
  (`domain::nbformat`); `RunnerError` lost its `Callback` stage (hook
  failures are boxed by adapters into `KernelError::Adapter`, e.g.
  `CallbackError`).
- **`BoxFuture` is gone**: ports use `#[async_trait(?Send)]` (`async fn`),
  runner/helper functions are plain `async fn`; the macro is re-exported at
  the crate root for downstream impls. `block_on` stays a generic std-only
  test driver in adapters.

## Amendment 3 — reframe as notebook-runtime (2026-11-26)

The module is reframed around its notebook basis (the code already was:
nbformat v4 documents, cells as the unit, `{notebook, cell}` references,
kernels):

- **Module/crate renamed**: dir `libs/rust/notebook-runtime/core`, crate
  `dyn-rt-notebook-runtime` (npm later `@dyn-rt/notebook-runtime`, façade
  feature `notebook-runtime`). `notebooks` was rejected — it implies a
  collection of documents; `notebook-dispatcher` implies routing (rejected);
  `notebook-runtime` names what the module is: the execution runtime for
  notebooks, tying back into dyn-rt = dynamic runtime.
- **Class renamed**: `Runner` → `NotebookRuntime`
  (`dyn_rt_notebook_runtime::NotebookRuntime::new(locator, kernel).run(&reference)`).
- **Positioning**: nbformat notebooks are the document model; cells are the
  execution unit; `Locator` is the notebook store (strict schema at the file
  boundary, open in memory), `Kernel` the executor/registry, `Context` the
  kernel's execution environment. The callable mode is the notebook-metadata
  extension (like magics). The runtime executes ONE cell per `run`; play /
  play-all / DAG entry are caller or adapter context.

## Amendment 4 — port ids, routing keys, and the FnRuntime (2026-11-26)

- **Id/routing system**: `Locator::id()` and `Kernel::id()` (default
  `type_name`) give every port a stable, cross-language identifier. Adapter
  vocabulary keys live in `adapters/keys.rs`: `REF_LOCATOR`/`REF_KERNEL`
  (reference fields naming which locator/kernel a reference targets),
  `DESC_ID`/`DESC_KIND`/`DESC_SCHEMES`/`DESC_CONTRACTS`/`DESC_LANGUAGES`
  (descriptor fields), plus the earlier `CTX_*` context keys. The domain
  keeps only wire-contract keys; the cell-level routing hint is
  `metadata.dynrt.kernel` (`domain::nbformat::DYNRT_KERNEL`). A future
  polyglot runtime routes by these ids/hints without the core knowing.
- **FnRuntime** (first adapter-built runtime, under `adapters/`): an
  in-program Rust function runtime.
  - `FnLocator` (`adapters/locators/fn_locator.rs`, id `fn`): resolves a
    `{fn: <slug>, args: {...}}` reference into a callable cell. Resolution
    only — the executable handler cannot ride in the cell (`Native` is
    Send+Sync; handlers may not be), so the slug is the portable token.
  - `FnKernel` (`adapters/kernels/fn_kernel.rs`, id `fn`): holds the
    function registry (`FnEntry` = handler + required args), serves the
    callable contract only (script cells get `UnsupportedSignature`), checks
    required args (`FnError::MissingArg`, boxed via `KernelError::Adapter`),
    drives `dynrt:hooks` cells itself (guarded by the `dynrt.hook` marker to
    avoid recursion), and builds its context via `full_context()`: `dynrt:*`
    capability keys answer through an `OverlayContext`, host keys through a
    `MapContext`.
  - `FnRuntime` (`adapters/runtimes/fn_runtime.rs`): bundle with
    `register`/`with_capability`/`into_runtime()` composing the two ports.
  - Separation of duties kept deliberately: locator = registry of
    _references_, kernel = registry of _executables_; both ports stay
    independent so a future PolyglotRuntime can mix locators and kernels.
- **Planned first customers**: the FnRuntime is the intended vehicle for
  revisiting the dynamic-function/hook bits of `schema` (validators,
  converters) and `metadatamodel`.

## Amendment 5 — dispatcher rebrand + prepare-as-resolution (2026-11-26)

- **Port renamed `Kernel` → `KernelDispatcher`**: the port is not one concrete
  kernel but the thing that FINDS one — a registry that resolves each cell to
  the concrete kernel executing it. `KernelError` → `KernelDispatcherError`;
  `RunnerError` → `NotebookRuntimeError` (variant `Kernel` → `Dispatcher`,
  display prefix `dispatcher:`). Concrete-kernel vocabulary (`FnKernel`,
  `metadata.dynrt.kernel` = the resolved kernel id, the `NotFound`
  "no kernel found" error) is unchanged — it names kernels, not the port.
- **`prepare` is the resolution step**: `KernelDispatcher::prepare` finds the
  concrete kernel for the cell and records its `id()` at
  `metadata.dynrt.kernel` IN THE CELL ENTITY (not a separate `PreparedCell`
  prop — `execute` never redoes the lookup). `Ok` ⇒ a kernel was found;
  `KernelDispatcherError::NotFound` ⇒ none exists (e.g. the cell's hint names
  an unknown id; both `FnKernel` and the testkit `MockKernel` enforce this).
  `prepare` is deliberately the CHEAP step: `NotebookRuntime::prepare` exposes
  locate + prepare only, so a notebook UI can show whether a cell is
  executable without running it. `NotebookRuntime` itself stays stateless —
  no last-prepared/output/error tracking; the ports expose the methods.
- **Lineage context keys renamed**: `dynrt:kernel.*` → `dynrt:dispatcher.*`
  (`CTX_DISPATCHER_DESCRIPTOR/KERNELS/LAST_CELL/CELLS/CELL`); `REF_KERNEL` →
  `REF_DISPATCHER` (`"dispatcher"`); descriptor `kind` is now `"dispatcher"`.
- **Locator renamed**: `FileStoreLocator` → `NotebookFileStoreLocator`
  (file `locators/notebook_file_store.rs`, id `"notebook-file-store"`) — the
  name says it resolves raw `.ipynb` notebook files. The cargo feature stays
  `file-store` (it also gates the general-purpose `adapters::nbformat`
  validator).

## Amendment 6 — provider / cell-executor port split; application layer removed (2026-11-26)

- **`NotebookRuntime` is now a domain PROVIDER PORT**, not a class: getters
  `locator()` / `dispatcher()` / `cell_executor()` plus
  `set_locator` / `set_dispatcher` / `set_cell_executor` overrides, with
  default `run` / `prepare` / `run_with_args` over locator + cell executor.
  Runtime-provider adapters implement it — the reference composition is
  `DynRtNotebookRuntime` (`adapters/runtimes/composed.rs`,
  `DynRtNotebookRuntime::new(locator, dispatcher)`); `FnRuntime::into_runtime()`
  returns one. Callers can reach or override any of the three ports through
  the provider (this is the seam later consumers like schema
  validators/converters will use).
- **New `NotebookCellExecutor` port**: `prepare_cell` / `execute_cell` on ONE
  already-located cell. A blanket impl makes every `KernelDispatcher` a cell
  executor (prepare + execute IS cell execution); a provider may instead
  return a CUSTOM executor (caching, metering, DAG-driving) that is not a
  dispatcher. Named "executor" because "dispatcher" is already taken by
  `KernelDispatcher` (the registry that routes to concrete kernels).
- **Distinct error enums per layer**: `NotebookCellExecutorError`
  (`Dispatcher` / `Adapter`), and `NotebookRuntimeError` gains a
  `CellExecutor(..)` variant — a `run` failure displays as
  `cell executor: dispatcher: …`, so it is always clear which layer broke.
- **`src/application/` is gone**: the ports' default methods carry the
  one-cell pipeline; the free `execute_cell` fn became the
  `NotebookCellExecutor` blanket method; `with_args` moved to domain.
  `tests/application.rs` → `tests/adapters/runtimes/composed.rs`.

## Amendment 7 — concurrency model (2026-11-26)

- Ports stay `#[async_trait(?Send)]`: futures are deliberately `!Send` because
  entity values are `Box<dyn Reflect>` and `Reflect` allows non-`Send` values.
  One cell's execution is single-threaded (`block_on` or a host's
  single-threaded executor); the core has no executor dependency.
- Multi-threading is adapter policy: fan out across cells with
  `std::thread::scope` / a worker pool (each worker drives `!Send` futures
  single-task; parallelism at cell granularity) — works today, no core change.
  A `send` feature (Send futures + `Send + Sync`-bounded entities, or GAT
  ports) is a possible later opt-in for hosts that must spawn a single run
  future; rejected for now to avoid taxing all consumers with `Send + Sync`.
  A `ParallelNotebookRuntime` adapter is planned with the boa/rust notebook
  runtime setup.

## Amendment 8 — dyn-rt v1 schema assets under libs/schemas (2026-11-26)

- The dyn-rt notebook extension vocabulary is now checked in as
  language-neutral JSON Schema (draft-04) assets at
  `libs/schemas/dynrt/v1/`, shared with the future TS port exactly like the
  official nbformat v4 schema: `dynrt.v1` (`metadata.dynrt` fragment),
  `cell.dynrt.v1`, `reference.notebook-file-store.v1`, `reference.fn.v1`,
  `descriptor.v1`, `hooks.v1`, plus `examples/` (one valid instance per
  schema + one invalid) and a README mapping every key to its Rust const.
  Each file is self-contained (internal `#/definitions` only) so any validator
  compiles it standalone; schemas are open (`additionalProperties: true`).
- Rust side: `adapters::nbformat` (behind `file-store`) exposes
  `DYNRT_V1_SCHEMA_JSON`, a generic `validate_json(schema_json, json)`, and
  `validate_dynrt_metadata`; the test suite validates every example asset
  through the same `jsonschema` stack as the file boundary.
- Validation stays adapter-side and opt-in per fragment: the file boundary
  remains the official nbformat schema; the dynrt assets cover references,
  descriptors, hooks and extended cells.

## Amendment 9 (same day) — domain organized by port

`src/domain/ports.rs` + the per-port error enums in `src/domain/error.rs` split into `src/domain/ports/{locator,context,dispatcher,executor,runtime}.rs` — one file per port role, each owning its base error enum (ADR 0002); `domain/error.rs` keeps only the shared adapter-level errors (`UnsupportedSignature`, `CapabilityNotFound`). Adapters were already grouped by the port they implement (`locators/`, `contexts/`, `kernels/`, `runtimes/`). All names stay flat re-exported (`dyn_rt_notebook_runtime::Locator`, `LocatorError`, …), so consumers are unaffected. Tests mirror: `tests/domain/{error.rs, ports.rs}`.

## Amendment 10 (same day) — channel/streaming semantics on the simple seam

Streaming layers onto the one-cell pipeline (`locate → execute → report`) as EVENTS, without changing any existing signature and without a new port hierarchy:

- `domain/ports/channel.rs`: the vocabulary — `OutputEvent` (`Stream{name,text}` / `Result{data}` / `Error{ename,evalue}`) and the `EventSink` port (`emit`, blanket-implemented for closures). One logical channel per execution; a wrapper server can later map these events onto iopub frames one-to-one.
- PROVIDED methods (every impl streams for free, emitting a single `Result`): `KernelDispatcher::execute_events(cell, ctx, sink)`, `NotebookCellExecutor::execute_cell_events(cell, sink)` (the blanket dispatcher impl delegates to `execute_events`), `NotebookRuntime::run_events(reference, sink)` (= locate + `execute_cell_events`).
- Adapters: `adapters/sinks/` (`CollectSink` records events; `BroadcastSink` = subscribe/unsubscribe fan-out). `FnKernel` overrides `execute_events` to emit the result's `outputs` array (stream/error/execute_result) before the final `Result` — the iopub-then-reply order. `DynRtNotebookRuntime`'s default `DispatcherCellExecutor` delegates `execute_cell_events` to the dispatcher so overrides propagate.

## Amendment 11 (same day) — one default registry runtime; hints grow tags/language/capabilities; mode hint

- **`DynRtNotebookRuntime` is THE default runtime and owns the registries**: it implements `Locator` and `KernelDispatcher` itself, routing internally, and `NotebookRuntime::locator()`/`dispatcher()` return the runtime itself. `new()` starts empty; `with(locator, dispatcher)` registers one of each as defaults. The separate polyglot routers are absorbed into it (path-notebook no longer wraps them).
- **Registry-like methods ON the `NotebookRuntime` port** (standardization; a custom runtime — e.g. multi-threaded — can override the whole thing): `register_locator` / `unregister_locator` / `list_locators` / `set_default_locator` and the kernel equivalents. The port's default bodies return the standard `NotImplemented` error (boxed into `NotebookRuntimeError::Adapter`, new variant) — so optional port methods uniformly signal "not supported by this runtime".
- **Routing hints** (reference → cell via `metadata.dynrt.*`, array order = importance): ordered id hints `locators` / `kernels`, then `scheme` (descriptor `schemes`), then `language` (descriptor `languages`), then ordered `tags` (descriptor `tags`), then ordered `capabilities` (descriptor `capabilities`), then the default. New keys: `REF_TAGS`/`REF_CAPABILITIES`/`REF_LANGUAGE`, `DESC_TAGS`/`DESC_CAPABILITIES`, `DYNRT_TAGS`/`DYNRT_CAPABILITIES`/`DYNRT_LANGUAGE`. Resolved ids are stamped at `metadata.dynrt.locator` / `.kernel`; `execute` re-reads them from `prepare`.
- **Execution-mode hint**: `metadata.dynrt.mode` = `"execute"` (default) | `"events"`; `NotebookRuntime::run_mode(reference, args, sink)` dispatches on it — `events` + a sink streams via `execute_cell_events`, otherwise plain `execute_cell`.
- Modules (fn backend, path-notebook) define only their expected cell/reference schema (the `dynrt` keys + descriptor tags/capabilities — documentation-by-contract); ports compose freely (a locator may call another locator, a kernel another kernel, a kernel may be a remote server), so the pipeline stays limitless.

## Amendment 12 (same day) — the fn backend becomes its own crate (`dyn-rt-rust-fn`)

The in-program Rust fn runtime splits out of notebook-runtime into `libs/rust/notebook-runtime/rust-fn` (`dyn-rt-rust-fn`): `FnLocator` (`fn/src/locator.rs`), `FnKernel` (`fn/src/kernel.rs`), `FnRuntime` (`fn/src/runtime.rs`), with their tests moved along. notebook-runtime keeps pure coordination (ports + the default registry runtime `DynRtNotebookRuntime` + testkit + sinks) and the callable-cell CONTRACT vocabulary (`Handler`/`InlineHandler`/`handler`/`fn_ref`/`fn_inline` and the `REF_FN`/`REF_ARGS` keys, since `dynrt.fn`/`dynrt.handler` are extended-nbformat keys). Consumers register the fn ports into the shared default runtime; the facade exposes the crate as feature `rust-fn` (`dyn_rt::rust_fn`). Modules define only their expected cell/reference schema — the pipeline stays limitless (locator→locator, kernel→kernel, kernel→remote).

## Amendment 13 (same day) — polyglot router adapters deleted; `SharedDispatcher` for one kernel across runtimes

With amendment 11 the routing moved INTO `DynRtNotebookRuntime`, so the standalone polyglot routers became a second, redundant router. path-notebook's `adapters/polyglot.rs` (`PolyglotLocator`/`PolyglotKernelDispatcher`) and its test suite are deleted; path-notebook ships only `CellRefLocator` (the `Locator` port) and `ComposedPathNotebookRuntime` (the `PathNotebookRegistry` port), which holds the one default runtime and exposes it via `runtime()`/`runtime_mut()`. Consumers add ports with the port's registry methods (`register_locator`/`register_kernel`/`set_default_*`).

New adapter `adapters::runtimes::SharedDispatcher` wraps an `Rc<dyn KernelDispatcher>` and delegates every method (including `execute_events`, so a wrapped kernel's streaming override survives): it lets ONE kernel instance (e.g. schema's single `FnKernel`) be registered into several runtimes/registries without cloning — schema's `DynRtSchemaRuntime::with_fn_kernel` wires both registries this way.

## Amendment 14 (same day) — `libs/rust/notebook-runtime/` group folder; descriptive crate names

The three related crates now live in one group folder `libs/rust/notebook-runtime/` (workspace `members` lists them explicitly; the bare folder is `exclude`d):

- `core/` — `dyn-rt-notebook-runtime` (unchanged crate name): the ports, the default registry runtime, testkit, sinks, contract vocabulary
- `rust-fn/` — `dyn-rt-rust-fn` (was `dyn-rt-fn`): the in-program RUST fn execution backend — its name now says what it offers. Facade feature `rust-fn`, module `dyn_rt::rust_fn` (was `fn-backend` / `fn_backend`).
- `jsonpath-notebook/` — `dyn-rt-jsonpath-notebook` (was `dyn-rt-path-notebook`): the JSONPath-keyed reference registry — "path" alone was not descriptive next to "jsonpath". Facade feature `jsonpath-notebook`, module `dyn_rt::jsonpath_notebook`; facade `schema-rust-fn` replaces `schema-fn`; schema's crate feature `fn` is now `rust-fn`. Docs: `docs/examples/rust/jsonpath-notebook.md`.

## Amendment 15 (same day) — the fn REGISTRY moves to the locator; the kernel only executes the cell-carried pointer

Splitting responsibilities in the rust-fn crate: the fn registry is now owned by the LOCATOR, not the kernel.

- New `FnRegistry` (`rust-fn/src/registry.rs`): the shared slug → `FnEntry { required_args, handler: Rc<dyn Handler> }` registry, `Rc`-shared with interior mutability, so registration is a `&self` operation and `FnLocator: Clone` clones share ONE registry. `FnError::MissingArg` lives here.
- `FnLocator` holds `registry: Rc<FnRegistry>` and `register(...)` builds on it. `locate` resolves a slug through the registry (unknown slug → `LocatorError::NotFound` at LOCATE) and embeds the function POINTER into the cell at `metadata.dynrt.handler`, keeping `metadata.dynrt.fn` (slug, introspection) and stamping `metadata.dynrt.required_args` (new nbformat key `DYNRT_REQUIRED_ARGS`). Inline-handler references behave as before.
- `FnKernel` owns NO registry: `execute` calls the pointer at `metadata.dynrt.handler` (a callable cell without one → `NotFound`) and enforces `required_args` at EXECUTE time — after `run_with_args` merged the cell's args, so path-notebook/schema entries still receive `{value, path}` args. `with_capability` stays on the kernel (execution context).
- New `SharedLocator` adapter (`core/src/adapters/locators/shared.rs`) mirrors `SharedDispatcher`: share one locator (e.g. one `FnLocator` with its registry) across runtimes.
- Consumers: `ComposedPathNotebookRuntime::with_fn(fn_locator)` (was `with_fn_kernel`) = `cell-ref` locator wrapping the given `FnLocator` + a plain `FnKernel`; `with_fn_ports(locator, dispatcher)` for a custom kernel. `CellRefLocator::with_fn_locator(...)` (public `fn_locator` field). `DynRtSchemaRuntime::with_fn(fn_locator)` / `with_fn_ports(locator, kernel)` share ONE registry (locator clone) and ONE kernel (`SharedDispatcher`) between the validator and converter registries.

## Amendment 16 (same day) — `FnRuntime` renamed `FnBackend`: only core implements `NotebookRuntime`

Naming cleanup after the registry move: exactly ONE type in the workspace implements `NotebookRuntime` — `DynRtNotebookRuntime` in core. The rust-fn crate's `FnRuntime` was a plain bundle (no `impl NotebookRuntime`) whose `into_runtime()` builds that one runtime, so it is renamed `FnBackend` (`rust-fn/src/backend.rs`) to stop implying a second runtime. `ComposedPathNotebookRuntime` (jsonpath-notebook) implements only `PathNotebookRegistry` and HOLDS a `DynRtNotebookRuntime` instance (the port requires `runtime() -> &dyn NotebookRuntime`); `DynRtSchemaRuntime` (schema) implements only `SchemaRuntime` and holds no runtime at all — it delegates through the provider's registries. Note: a literal single shared runtime INSTANCE across registries is not expressible while ports return references (`&dyn Locator`, `&str` from `id()`), so registries share the port registries instead, via `SharedLocator`/`SharedDispatcher`.

## Amendment 17 (same day) — `Locator` reframed as `SourceService` (Jupyter contents-service alignment)

The `Locator` port is renamed `SourceService` (`domain/ports/source.rs`): a source RETRIEVES a cell by opaque reference (`retrieve(reference) -> cell`; was `locate`). The runtime's registry of sources is the "source service" users extend: `register_source` / `unregister_source` / `list_sources` / `set_default_source` (was `register_locator` / …), `NotebookRuntime::source()` (was `locator()`), `set_source`. Wire keys renamed: `REF_LOCATOR(S)` → `REF_SOURCE(S)`, `DYNRT_LOCATOR(S)` → `DYNRT_SOURCE(S)` (values `"source"`/`"sources"`), descriptor `kind: "locator"` → `"source"`, `LocatorError` → `SourceError`, `NotebookRuntimeError::Locator` → `Source`. Adapters: `FnSource`, `CellRefSource`, `SharedSource`, `NotebookFileStoreSource`, `MockSource`; `adapters/locators/` → `adapters/sources/`; the dynrt v1 JSON-schema assets (`libs/schemas/dynrt/v1`) updated to match. Rationale: Jupyter's contents service manages the store of cell content while a source is one retrieval backend — the runtime holds the source registry, and jsonpath-notebook provides the path-keyed contents service on top (ADR 0013 amendment 6).

## Amendment 18 (same day) — `ContentsService` becomes a core port; sources own cells, contents curates and proxies

A new core port `ContentsService` (`domain/ports/contents.rs`) sits between the sources and the runtime, mirroring Jupyter's split between retrieval backends and the contents service that manages/curates content:

- **Sources own the cells.** `SourceService::retrieve` is unchanged — a source (local file store, fn registry, remote) is the retrieval backend that materializes a cell from a reference.
- **Contents curates references and proxies fetch-by-reference.** `ContentsService::retrieve(reference)` resolves the curated reference (e.g. score a JSONPath pattern against the path→reference store) and then delegates the actual fetch to the source that owns the cell — local and remote sources mix freely behind one contents. CRUD (`save`/`delete`/`list`) are OPTIONAL port methods (default bodies return the standard `NotImplemented` adapter error), so a read-only proxy contents stays valid while a managing contents (jsonpath path store, the fn slug registry) overrides them.
- **The one default runtime implements the port as the router.** `DynRtNotebookRuntime` implements `ContentsService` (id `"composed"`): `retrieve` picks a registered contents service (ordered `contents` id hints → single `content` hint → scheme match against descriptor `schemes` → default), tries its `retrieve`, and on `NotFound`/`UnsupportedReference` falls back to the source registry. Successful lookups stamp `metadata.dynrt.content` (new nbformat key `DYNRT_CONTENT`/`DYNRT_CONTENTS`, reference keys `REF_CONTENT`/`REF_CONTENTS`); source-fetched cells keep `metadata.dynrt.source`. `save`/`delete` route to the picked contents; `list` fans out over all registered contents.
- **The run pipeline goes through contents.** All `NotebookRuntime` run/prepare defaults (`run`, `run_with_args`, `run_events`, `run_with_args_events`, `run_mode`) now resolve the cell via `self.contents().retrieve(reference)` (which falls back to sources), so a curated reference and a raw source reference execute identically. `NotebookRuntime` gains `contents()` / `set_contents()` and registry methods `register_contents` / `unregister_contents` / `list_contents` / `set_default_contents` (all defaulting to `NotImplemented`); `NotebookRuntimeError` gains a `Contents(ContentsError)` variant.
- **Contents overriders:** `dyn-rt-jsonpath-notebook`'s `JsonPathContentsService` implements the core port (id `"jsonpath"`, schemes `["path"]`; ADR 0013 amendment 7) and `dyn-rt-rust-fn`'s `FnSource` implements it too (id `"fn"` — `save({fn: slug}, cell)` registers the cell-carried handler into the shared `FnRegistry`, `delete` unregisters, `list` enumerates `{fn: slug}` references, `retrieve` proxies to its own `SourceService` impl). `FnBackend::into_runtime()` registers the fn source as BOTH the default source and the default contents (`DynRtNotebookRuntime::with_contents`).
- Testkit: `MockContents` (map-backed contents with full CRUD on `{id}` references). New suites: core `tests/adapters/runtimes/contents.rs` (routing by hint/default, source fallback, CRUD, run-through-contents), rust-fn `tests/fn_contents.rs`, jsonpath-notebook `tests/adapters/registry/contents.rs`. dynrt v1 schema assets: descriptor `kind` gains `"contents"`, new `reference.path.v1.schema.json`, `content`/`contents` keys documented on references and stamped as `metadata.dynrt.content`.

## Amendment 19 (same day) — Kernel/KernelDispatcher split + the three default registries; jsonpath-notebook knows no source/kernel in code

Each side of the runtime is now split into a LEAF port + a DEFAULT SEARCHABLE REGISTRY, mirroring the source/contents split of amendment 18:

- **Execution side**: new leaf port `Kernel` (`domain/ports/kernel.rs`) — `id()`/`descriptor()` (kind `"kernel"`)/`context()`/`prepare(cell)`/`execute(cell, ctx)`/`execute_events(…)`, with base error `KernelError` (mechanical `From` conversions to/from `KernelDispatcherError` keep display strings stable). `KernelDispatcher` is now the PROXY/REGISTRY role: `prepare` resolves the concrete kernel for the cell (an unregistered `dynrt.kernel` hint is an explicit `NotFound`), stamps the resolved id, and `execute`/`execute_events` delegate to it. `Handler::call` now returns `KernelError`. `Box<dyn KernelDispatcher>` is itself a dispatcher (delegating blanket impl), so a custom dispatcher override also satisfies the executor slot via the existing blanket `NotebookCellExecutor` impl.
- **Default registries** (core adapters, one folder per port): `adapters/sources/registry.rs` `SourceRegistry` (insertion-ordered `Vec<(id, Rc<dyn SourceService>)>` + default; `pick` = ordered `sources` hints → `scheme` → `language` → ordered `tags` → ordered `capabilities` → default; implements `SourceService` as the router, stamping `metadata.dynrt.source`), `adapters/dispatchers/registry.rs` `KernelRegistry` (same shape over `Rc<dyn Kernel>`, implements `KernelDispatcher`, stamps `metadata.dynrt.kernel`), `adapters/contents/registry.rs` `ContentsRegistry` (implements `ContentsService`; picks by `contents`/`content` hints → scheme → default, falls back to a shared `Rc<SourceRegistry>`, stamps `metadata.dynrt.content`) and `adapters/contents/proxy.rs` `ProxyContents` (the DUMB default contents: retrieve = source-registry retrieve, CRUD = `NotImplemented`; for testkit/simple runtimes without a curated contents). Routing-hint stamping is shared in `adapters/hints.rs` (`stamp_reference_hints` / cell-level `stamp_hints`). `CellRefSource` moved from jsonpath-notebook into core (`adapters/sources/cell_ref.rs`) and now serves ONLY the `cell` scheme — `fn` references belong to the backend's source, routed by the registry.
- **The one default runtime composes them**: `DynRtNotebookRuntime` now implements ONLY `NotebookRuntime` and holds `Rc<SourceRegistry>` + `Rc<ContentsRegistry>` + `Rc<KernelRegistry>` (+ optional custom executor/dispatcher overrides); `source()`/`contents()`/`dispatcher()` return the registries, `cell_executor()` the kernel registry (or an override), and the `register_*`/`unregister_*`/`list_*`/`set_default_*` port methods delegate to them. `with(source, kernel)` / `with_contents(contents, source, kernel)` take leaf ports. `SharedKernel` (Rc<dyn Kernel> delegating adapter) joins `SharedDispatcher` for sharing one instance across registries.
- **The seam is now explicit**: `dyn-rt-rust-fn` provides ONLY leaf adapters — `FnSource` (`SourceService` + `ContentsService` over the slug registry) and `FnKernel` (`Kernel`) — everything else is default. `dyn-rt-jsonpath-notebook` provides ONLY a contents adapter (`JsonPathContentsService`); its `with_fn*` constructors (which hard-coded the fn source) are DELETED and the `dyn-rt-rust-fn` dependency moved to dev-dependencies — `new(source, kernel)` takes ANY ports, so a remote source needs no code change here. Its files are renamed `registry` → `contents` (`domain/contents.rs`, `adapters/contents/composed.rs`, tests mirror) to match the port. Schema/metadatamodel consumers override specific methods/ports while inheriting the defaults ("bending bits and pieces to the desired will") — e.g. schema's `with_fn_ports` shares one `FnSource` registry + one `FnKernel` (via `SharedKernel`) between its two registries.
- Tests: new `tests/adapters/runtimes/registries.rs` (SourceRegistry pick order + stamping, KernelRegistry prepare/execute/NotFound, ProxyContents proxy + NotImplemented CRUD, empty ContentsRegistry fallback), `tests/adapters/sources/cell_ref.rs` (moved from jsonpath-notebook, cell-scheme only). Descriptor schema `kind` enum gains `"kernel"`; the negative example is now `kind: "router"`.

## Amendment 20 (same day) — registry-like runtime methods take `&self`; ONE default runtime can be shared via `Rc`

The registry-like `NotebookRuntime` methods (`register_*` / `unregister_*` / `list_*` / `set_default_*`) now take `&self` — the default registries are interior-mutable, so a single `DynRtNotebookRuntime` can be SHARED via `Rc` across consumers (the `set_*` whole-port overrides stay `&mut self`). `JsonPathContentsService` consequently holds `runtime: Rc<DynRtNotebookRuntime>`: `new(source, kernel)` wraps its own, and the new `with_shared_runtime(Rc<...>)` adopts an existing shared one (its `runtime_mut()` is replaced by `runtime()` + `runtime_rc()`; the port's `runtime()` returns `&dyn NotebookRuntime` off the `Rc`). This is how schema's `with_fn`/`with_fn_ports` run BOTH registries (validators, converters) on ONE default runtime instance sharing one fn registry + one `FnKernel` — pinned by a `std::ptr::eq` test. Consumers therefore override the four PORTS (source/contents/kernel/executor) or extend defaults per method; they do not wrap the runtime. No hooks system was added to `NotebookRuntime` for this: execution-lifecycle hooks already exist at the kernel level (`dynrt:hooks` begin/output/end around `execute`), and runtime-level hooks (if ever wanted) would be optional port methods with `NotImplemented` defaults — the same pattern as the registry methods.

## Amendment 21 (same day) — the `Composed*` nomenclature is dropped

The `Composed*` type names are renamed to drop the "composed" qualifier: `ComposedNotebookRuntime` → `DynRtNotebookRuntime` (runtime `id()` `"composed"` → `"dynrt"`), with files/modules renamed along (`adapters/runtimes/composed.rs` → `adapters/runtimes/dynrt_runtime.rs`). Cross-module: `ComposedPathContentsService` → `JsonPathContentsService` (ADR 0013), `ComposedSchemaRuntime` → `DynRtSchemaRuntime`, `ComposedSchemaProvider` → `DynRtSchemaProvider` (ADR 0014), `ComposedPathRegistry` → `JsonPathRegistry` (ADR 0012; the port trait stays `PathRegistry<V>`). Earlier amendment texts above keep the names as they were at the time of writing — intermediate names like `ComposedPathNotebookRuntime` / `ComposedContentsService` are superseded by `JsonPathContentsService`.
