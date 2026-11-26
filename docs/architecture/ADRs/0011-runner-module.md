# ADR 0011 — Runner module: execution substrate over the dynamic layer

- Status: proposed (refines the draft spec in `.tmp/runner-module-...md`)
- Date: 2026-11-26
- Amends: ADR 0002 (layering), ADR 0004 (fixtures), ADR 0007 (module org), ADR 0010 (terminology)

## Context

The draft runner spec proposes an execution substrate: a `Runner` composing
three ports (`Locator`, `KernelFinder`, `PostHandler`) plus a `Kernel` stream
port, walking `locate → find → execute → post → follow invoke` with a depth
budget. Documents are nbformat v4 notebooks with dyn-rt config namespaced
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
- **Ports (domain, std-only):** `Locator`, `KernelFinder`, `Kernel`,
  `PostHandler`, each with its own closed error enum; `RunnerError` wraps all
  of them plus `Guard(String)`. Async via native async-fn-in-trait (edition
  2024) with generic `Runner<L, F, P>` — **no `async-trait` dependency, no
  executor dependency** in core; the output stream is a domain trait with
  `async fn next(&mut self) -> Option<Entity>` (std-only), TS side an async
  generator. No `serde`/`regex` in domain or application (ADR 0002) — the
  JSON carrier is `shared::Value`, serde only in adapters.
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
  without implementing `Reflect` itself; values the core must *understand*
  implement the shape traits. Bare `Any` remains the downcast mechanism
  inside `Native`. `RunContext.vars` is an `Entity`, not JSON-limited.
- **Two-boundary nbformat rule:** strict nbformat v4 (structure + field
  keys, official JSON-schema validation) at the **file boundary** — load and
  persist; schema-invalid `.ipynb` ⇒ `LocatorError::InvalidNotebook`. In
  memory, entities are open and may hold any reflected value (especially
  `metadata.dynrt` props). Wire serialization is an adapter concern:
  representable values serialize as JSON (`shared::Value`); native values
  via adapter encoders or explicit placeholder refs
  (`{"kind":"dynrt.native","ref":"…"}`) — never silently dropped, never a
  runtime type error; cross-boundary attempts surface as `guard_notes`.
- **Directives:** an output map (`NbOutput`) with `output_type`
  `display_data`/`execute_result` whose `data` mime-bundle contains the
  reserved key `application/vnd.dynrt.directive+json` carries
  `{kind:"invoke", notebook, cell, args, strategy}`. A directive is a
  request; the base walker only executes `invoke` (depth-budgeted, default
  64, trips recorded in `guard_notes`, never panic); strategies are
  adapter/post-handler policy carried in open keys.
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
  bump (post-1.0.0).
- `reflect` gains the `Native` wrapper (small, additive).
- The `.tmp` draft spec should be updated to match (entity type, ordering,
  serde→Value, AFIT, module name) before implementation starts.
