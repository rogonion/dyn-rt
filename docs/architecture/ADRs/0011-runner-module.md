# ADR 0011 — Runner module: execution substrate over the dynamic layer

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
  core (the schema module will later consume it with its own PostHandler);
  nbformat notebooks are one locator adapter (`FileStoreLocator`), not the
  module's identity. The module slots in **after** the existing modules —
  it is standalone (no imports from shape/schema modules), so build order is
  free; `path|reflect|shared|schema|manipulation|metadatamodel → runner`.
- **Ports (domain, std-only):** exactly three — `Locator`, `Kernel` (with its
  `OutputStream`), `PostHandler` — each with its own closed error enum;
  `RunnerError` wraps all of them. There is deliberately **no finder port and
  no separate connection**: `Kernel::execute(cell, args)` resolves the
  concrete kernel for the cell as the first step of execution (hint →
  language → default), so whoever implements `Kernel` is the registry
  implicitly, and the returned `KernelExecution { descriptor, stream }`
  records which kernel ran. Async via **boxed futures**
  (`BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + 'a>>`) — **no
  `async-trait` dependency, no executor dependency**, every trait stays
  dyn-compatible. The futures are NOT `Send`: entity values are plain
  `Box<dyn Reflect>` and `Reflect` deliberately allows non-`Send` values
  (e.g. `RefCell`), so the walker is single-task (a `Send` variant can come
  later as an adapter). No `serde`/`regex` in domain or application
  (ADR 0002) — the JSON carrier is `shared::Value`, serde only in adapters.
- **Dumb core:** the `Runner` is a pure middleman: `locate → execute →
posthandle`, full stop. Each streamed output item is handed to
  `PostHandler::handle(&item)` as it arrives (never buffered), and `handle`
  returns `BoxFuture<Result<(), PostError>>` — handled or not. The walker
  tracks NOTHING (no results/artifacts, no `RunContext`, no budgets) and
  `run()` returns plain `Ok(())`/the first error. There is no `finish`, no
  action vocabulary, no per-call port passing: a handler that needs the
  locator or kernel wires them into itself at construction (the runner
  composes the three ports in one class, so implementors can hold the other
  ports directly). DAG/graph continuation, directive interpretation,
  collection, guards and depth budgets are entirely adapter policy — the
  stateful adapter objects (testkit fakes, a future `BoaRunner`) keep their
  own history in interior mutability (`MockKernel::last_cell`,
  `MockPost::seen/notes` are the pattern). `Kernel::descriptor()` and
  `Kernel::last_cell()` (default `None`) let kernels expose identity and
  execution history the same way.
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
  request the **PostHandler adapter** interprets (the handler wires its own
  locator+kernel at construction and can locate and execute the target cell
  itself, applying its own strategy and depth budget); the base walker never
  looks at directive contents.
- **Reference adapters v1:** `FileStoreLocator`, `StaticKernelRegistry`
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
  they implement — `locators/`, `runners/` (complete mock/real runner compositions), later `kernels/`, `post/` — one file per
  impl; everything else (e.g. `block_on`) stays flat. Tests mirror this:
  `tests/adapters/locators/…`.
- `reflect` gains the `Native` wrapper (small, additive).
- The `.tmp` draft spec should be updated to match (entity type, ordering,
  serde→Value, AFIT, module name) before implementation starts.
