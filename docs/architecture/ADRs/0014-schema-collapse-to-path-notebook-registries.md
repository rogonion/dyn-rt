# ADR 0014 — Schema collapses to converter/validator registries over path-notebook

## Status

Accepted (implemented in `libs/rust/schema`).

## Context

The schema module originally mirrored go-json's schema: a `Schema`/`SchemaNode`
entity tree (`domain.rs`), a validation loop and a conversion loop
(`application/{validation,conversion,path}.rs`), and `schema_at_path` resolution.
That tree was the rigid loop the user wanted gone: with the notebook-runtime
(ADR 0011) and path-notebook (ADR 0013) in place, "validation" and "conversion"
are just **notebook entries keyed by JSONPath** — a `PathRegistry<EntityMap>` of
locator references plus the runtime that executes them. The metadatamodel owns
the field/group definitions, so the schema entity was duplicated responsibility
anyway.

## Decision

The schema crate keeps its name and crate but loses the entity: no
`Schema`/`SchemaNode`/`SchemaSet`/`SchemaShape`, no `schema_at_path`, no
validation/conversion loops. What remains:

- **Ports (`src/domain/ports.rs`)**:
  - `SchemaProvider` — supplies the two registries, both
    `PathNotebookRegistry` (ADR 0013): `validators()` / `converters()` plus
    `set_*`. The metadatamodel supplies its own provider (field/group hook
    slugs looked up by path).
  - `SchemaRuntime` — provider + execution, with the use cases as **default
    methods on the port** (like ADR 0011/0013): sync `has_converter_at` /
    `has_validator_at(path, include_default)` and async `validate_at` /
    `convert_at`.
- **Matching** (owned by the path registry/lineage index, ADR 0012): closest
  first by path score (exact > wildcard > descent > root-level). The EXPLICIT
  default slot (`default_reference`) is tried last ONLY when
  `include_default` is set — `$` / `$[*]` are ordinary least-specific patterns,
  never an implicit default. `try_all` (conversion) walks down to lesser
  matches when an attempt fails; `all_matches` (validation) aggregates errors
  from every match.
- **Entry conventions**: every entry runs via `run_with_args(reference,
entry_args(path, value))` — args carry `value` + canonical `path`. A
  validator returns `Ok(entity)` (invalid when it carries `valid: false`) or
  `Err`; a converter returns `Ok(entity)` whose `value` prop is the result
  (else the whole entity — `result_value`).
- **Application**: the DEFAULT converter/validator over pure `TypeInfo`
  (`convert_by_type_info` / `validate_by_type_info` — the scalar coercions
  ported from go-json, used when no registry entry matches, e.g. manipulation
  `set` with no runtime) and the tree walks (`validate_tree` / `convert_tree`):
  the STATIC recursive walk over collection kinds is preserved; only the
  per-node dispatch goes through the registry at each concrete path.
- **Adapters**: `composed` (`DynRtSchemaProvider` / `DynRtSchemaRuntime`,
  incl. `with_fn_kernel` — both registries share one `FnKernel` behind
  polyglot locator/dispatcher, feature `fn`) and `deser` (text formats,
  feature `deser` — the only serde import, parsing into reflected `Value`s;
  conversion of the parsed data goes through the registry use cases).
- **Errors** (`error.rs`): one closed `#[non_exhaustive]` enum — `NoConverter`,
  `ConversionFailed { path, attempts }`, `ValidationFailed`, `ExecutionFailed`,
  `InvalidPath`, `DeserializationFailed`, `Adapter(Box<dyn Error>)`.

## Consequences

- `manipulation::set` is now `async` and takes `Option<&dyn SchemaRuntime>`:
  with a runtime, the converter registry is consulted at each concrete path
  (`has_converter_at` → `convert_at(try_all + include_default)`); without one,
  the TypeInfo fallback runs. Setting a JSON array into a typed sequence field
  appends element-wise (each element coerced to the element type) — the go
  behavior the unflattener relies on. Schema-node-driven creation of
  intermediate structures is gone: missing map entries/sequence elements are
  created from the destination type's constructor/zero (`TypeInfo::construct`
  / `reflect_zero`); an empty `Option` mid-path is a plain error unless a
  converter registry handles the path.
- **reflect fix this exposed**: `type_info::<T>()` used `TypeInfo::of` (no
  constructor) even for `#[reflect(new)]` types. The free fn now delegates to
  a new provided `Reflect::reflect_type_info()`, which the derive overrides
  under `#[reflect(new)]` to register `TypeInfo::of_constructible` — so
  `TypeInfo::construct()` works for derive types.
- metadatamodel's flattener/unflattener/database are async now and take the
  runtime instead of a `Schema`; its fieldcolumns carry `converter` /
  `validator` EntityMaps looked up from the provider registries by path.
- **Breaking change**: the schema entity API is removed. Rust workspace moves
  to **2.0.0** (TS mirror follows on its own versioning).
- The deser adapters are retained; they parse text into `Value` and conversion
  hooks into the new registry system.

## Amendment 2 (same day) — domain/adapters organized by port

`src/domain/ports.rs` splits into `reference.rs` (the shared entry contract: `entry_args` / `result_value`, options, outcome), `provider.rs` (the `SchemaProvider` port), and `runtime.rs` (the `SchemaRuntime` port); the module error moves to `src/domain/error.rs`. Adapters group by port: `adapters/runtime/composed.rs` (`SchemaProvider`/`SchemaRuntime`), `adapters/deser.rs` stays at the root (input adapter, no port). All names stay flat re-exported (`dyn_rt_schema::{SchemaRuntime, SchemaError, ...}`); consumers unaffected. Tests mirror the folders.

## Amendment 3 (same day) — streaming through validate/convert

`SchemaRuntime` gains provided `validate_at_events` / `convert_at_events` — same reference selection (shared `validator_refs` / `converter_refs` helpers) and same outcome/result semantics, but each entry execution streams `OutputEvent`s into the sink via `run_with_args_events` (ADR 0011 amendment 10, ADR 0013 amendment 3).

## Amendment 4 (same day) — schema uses ONE shared default `NotebookRuntime`; no runtime override, no runtime hooks needed

`DynRtSchemaRuntime` implements ONLY the `SchemaRuntime` port — it never wraps or overrides `NotebookRuntime` (ADR 0011 amendment 20). The override surface is exactly the ports: the two `PathContentsService` registries (validators/converters = the contents port) plus the `SchemaRuntime` default methods (`validate_at`/`convert_at`/…), which drive entries through the default runtime's `run_with_args`. `with_fn`/`with_fn_ports` build ONE `Rc<DynRtNotebookRuntime>` (fn source as default source+contents, `SharedKernel` fn kernel) and hand it to both registries via `JsonPathContentsService::with_shared_runtime`, so validators and converters execute on the SAME default runtime instance (pinned by a `ptr::eq` test); `DynRtSchemaRuntime::runtime()` exposes it. Consequence for the hooks question: converters/validators do NOT need a hooks system on `NotebookRuntime` — the lifecycle hooks that matter (begin/output/end around an execution, streaming) already live at the kernel level (`dynrt:hooks`), and schema's per-path behavior is the contents port + `SchemaRuntime` methods, all inheriting the runtime defaults. If a runtime-level hook is ever needed (e.g. before locate / after execute), it would be an optional `NotebookRuntime` method with a `NotImplemented` default — the established optional-method pattern — not a new system.

## Amendment 5 (same day) — `ComposedSchemaRuntime`/`ComposedSchemaProvider` renamed `DynRtSchemaRuntime`/`DynRtSchemaProvider`

The schema adapters drop the `Composed*` qualifier: `ComposedSchemaRuntime` → `DynRtSchemaRuntime`, `ComposedSchemaProvider` → `DynRtSchemaProvider` (file `adapters/runtime/composed.rs` → `adapters/runtime/dynrt_runtime.rs`, tests mirror). See ADR 0011 amendment 21 for the full rename map.
