# ADR 0016 — Remove the `shared` crate and the `json` module; overrules ADR 0010

## Status

Accepted (implemented). **This ADR overrules ADR 0010.**

## Context

ADR 0010 made `json` name a built-in JSON data model: the `shared` crate's
`Value`/`Number`/`JsonError`, re-exported by the facade as `dyn_rt::json`.
That gave the library a JSON connotation the dynamic layer doesn't need: the
whole point of dyn-rt is operating over the language's OWN types. Keeping a
built-in `Value` forced implicit conversions at the edges (the flattener
converting source values into `Value` cells, groupindex signatures limited to
`Value`, metadatamodel props limited to JSON-representable values, so hook
references with real functions couldn't live in props).

## Decision

- **The `shared` crate is deleted.** No `shared::Value`, `Number`, or
  `JsonError` anywhere in non-test code.
- **The facade `json` module and `json` feature are removed** (ADR 0010
  overruled). In the Rust ports the JSON representation is
  `serde_json::Value` via reflect's feature-gated `serde-json` adapter
  (full `Reflect`/`ReflectMap`/`ReflectSequence`/`ReflectNew` — its zero is
  `Null`); dynamic maps are `EntityMap` (insertion-ordered). Text
  (de)serialization lives in schema's `deser` adapters (serde). The facade
  gains feature `serde-json`.
- **Tests use `serde_json::Value`** (`json!` macro) in place of the old
  `shared::Value` fixtures; where fixtures don't need heterogeneity they use
  native container types (test-support).
- **Flattener cells are any reflected value**: `FlattenedRow =
Vec<Box<dyn Reflect>>`; the flattener only CLONES the source value into the
  cell — no conversion to a JSON shape. `unflattener` reads cells as
  `&dyn Reflect`.
- **GroupIndex signatures** render any `&dyn Reflect` to a stable string via
  the core required method `Reflect::reflect_stable_string` (recursive
  renderer `reflect::application::stable_string`: unwrap indirections and
  `Option::Some`, scalars to their string form, sequences `[a|b]`, maps
  `{k:v}`, structs `TypeName#{field:v,...}`, enums `Variant(payload)`, else
  the type name). Like `reflect_clone`, the recursion over children goes
  through each child's OWN `reflect_stable_string`, so an adapter override
  applies at every depth; guard-based indirections (`RefCell`/`Mutex`) can't
  hand out a plain reference, so they borrow inside `reflect_get_inner` and
  render through the inner value's method there. It is a REQUIRED trait
  method — the derive emits the generic renderer, manual `impl Reflect`
  blocks delegate to it — so every `dyn Reflect` participant is guaranteed to
  provide it and groupindex just calls `value.reflect_stable_string()`.
- **Filter query documents are `EntityMap`** (model-like documents), so
  complex built-in values can appear in conditions.
- **metadatamodel model is `EntityMap`** (ADR 0015) — already landed.

## Consequences

- Historical mentions of `shared`/`json` in ADRs 0001/0003/0007/0008/0010/0011
  and the READMEs are superseded by this ADR; `docs/examples/rust/shared.md`
  is removed, other example docs use `serde_json::Value` (feature
  `serde-json`) or native/`EntityMap` values.
- One behavioral note: `serde_json::Map` is key-ordered by default; where
  insertion order matters, `EntityMap` is the map to use (cross-language
  byte-identical output relies on `EntityMap`/insertion-ordered maps, not on
  serde_json::Map).
- TS mirror: same direction (drop the TS `shared`/`json` module in the mirror
  pass; `unknown`/structural types + JSON via the platform's JSON).
