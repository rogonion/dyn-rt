# ADR 0015 — The metadata model document is an `EntityMap` tree

## Status

Accepted (implemented in `libs/rust/metadatamodel`).

## Context

`core::domain::MetadataModel` was a type alias for `shared::Value` — the model
was a JSON-only tree. That caps what a prop can hold: a validator/converter
hook, a UI event handler, or a notebook locator reference with a REAL function
inside (`InlineHandler`, non-Send closures) cannot live in a JSON `Value`.
With the notebook-runtime (ADR 0011) and path-notebook (ADR 0013), props are
exactly where such references belong (e.g. `converter` / `validator` props on
fieldcolumns are `EntityMap` locator references already).

## Decision

`pub type MetadataModel = EntityMap` (`dyn_rt_reflect::EntityMap`). The model
is a tree of entity maps / sequences of entities / scalars / any reflected
value. Structural conventions are unchanged: `group:fields` is an array whose
`[0]` is the fields map (in Rust: `Vec<EntityMap>`), each field entry is an
array whose `[0]` is the props map, `group:path_key` templates keep `[*]` to
the end.

Core helper signatures moved with it (`core::application`):
`prop() -> Option<&dyn Reflect>`, new `prop_str()`, `fields_of() ->
&EntityMap`, `props_of(&dyn Reflect) -> &EntityMap`, the `_mut` variants,
`set_prop(&mut EntityMap, key, Box<dyn Reflect>)`, `merge_props(&mut
EntityMap, &EntityMap)`. All subdomains (fieldcolumns, database, iter, filter,
flattener, unflattener) migrated; model-side reads use `get_str` /
`reflect_scalar_*` / `EntityMap` downcasts instead of `Value::as_*`.

**What deliberately stays `shared::Value`**: data, not model — flattened
table cells (`FlattenedRow = Vec<Value>`), groupindex signature rows, filter
query-condition documents, and all test source-data fixtures. `Value` remains
`Reflect`, so manipulation/schema operate on them unchanged. The full removal
of `shared::Value` (tests would use `serde_json::Value` via reflect's
serde-json adapter, or `EntityMap`) is a separate later step; the remaining
touchpoints are: `shared` itself, reflect's `Value` adapters
(`adapters/{value,map,sequence}.rs`, `into_value`), manipulation's
`construct_value`/`convert_path_key` + all its tests, schema's
`convert_by_type_info` `Value`/`Number` arms + `walk::key_to_string`,
test-support fixtures, the facade `json` module, `tests/smoke.rs` and the two
facade examples.

## Consequences

- Model props can carry non-JSON reflected values (fn hook references,
  native handles) — the metadatamodel can now supply the `SchemaProvider`
  registries of ADR 0014 with real in-program handlers as entries.
- Model construction in code/tests uses `entity_map! { key => value, ... }`
  (values auto-boxed; arrays are plain `vec![...]`).
- No behavior change: all metadatamodel suites pass unmodified in shape
  (case tables kept, only the model builders changed).
