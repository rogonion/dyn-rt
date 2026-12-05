# dyn-rt (Rust)

dyn-rt is a **dynamic runtime layer over Rust's own data types** — built-ins
and user structs/enums alike — explored and manipulated at any tree depth via
JSONPath-style paths, reflection, and schemas. A metadata-model layer sits on
top. There is no built-in JSON value model: JSON values are `serde_json::Value`
via the `serde-json` feature (reflect's serde adapter), and dynamic maps are
`EntityMap` (ADR 0016 overrules ADR 0010).

One crate, one cargo feature per module, so dependents only compile what they
use (ADR 0003):

| Feature (module)         | What it provides                                                                                                                                                  |
| ------------------------ | ----------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `jsonpath` (default)     | JSONPath parsing/resolution over any reflected tree                                                                                                               |
| `reflect` (default)      | Runtime reflection over native types (`Reflect*` traits, `dyn-rt-reflect` + `reflect-derive`)                                                                     |
| `schema` (default)       | Converter/validator registries keyed by JSONPath (ADR 0014)                                                                                                       |
| `manipulation` (default) | `DynObject`: get / set / delete / for_each at a JSONPath; `are_equal`                                                                                             |
| `metadatamodel`          | The metadata model as an extensible `EntityMap` tree + subdomains (core, address, fieldcolumns, database, iter, filter, flattener, unflattener, groupindex, rows) |
| `serde-json`             | `serde_json::Value` as a reflected JSON value                                                                                                                     |
| `deser`                  | Text deserialization (serde json/yaml/toml) into reflect-able values                                                                                              |

```rust
use dyn_rt::manipulation::DynObject;
use dyn_rt::reflect::{box_reflect, entity_map};

let mut doc = entity_map! {
    "ID" => vec![101i64],
    "Address" => vec![entity_map! { "City" => vec!["Nairobi".to_string()] }],
};

let mut obj = DynObject::new(&mut doc);
let found = obj.get("$.ID[0]").unwrap();        // 1 value
let cities = obj.get("$..City[*]").unwrap();    // recursive descent
// set is async (converter registry may execute):
// block_on(obj.set("$.ID[0]", &box_reflect(7i64))).unwrap();
obj.delete("$.Address").unwrap();
```

Runnable tour through every module:

```sh
cargo run -p dyn-rt --example modules --features metadatamodel
cargo run -p dyn-rt --example schema_deser --features deser
```

**Full per-module examples (verified, incl. complex nested shapes):**
<https://github.com/rogonion/dyn-rt/tree/main/docs/examples/rust> —
[shared](https://github.com/rogonion/dyn-rt/blob/main/docs/examples/rust/shared.md) ·
[path](https://github.com/rogonion/dyn-rt/blob/main/docs/examples/rust/jsonpath.md) ·
[reflect](https://github.com/rogonion/dyn-rt/blob/main/docs/examples/rust/reflect.md) ·
[schema](https://github.com/rogonion/dyn-rt/blob/main/docs/examples/rust/schema.md) ·
[manipulation](https://github.com/rogonion/dyn-rt/blob/main/docs/examples/rust/manipulation.md) ·
[metadatamodel](https://github.com/rogonion/dyn-rt/blob/main/docs/examples/rust/metadatamodel.md)

See the repository for full docs: <https://github.com/rogonion/dyn-rt>
(ADRs in `docs/architecture/ADRs/`, long-form descriptions in
`docs/architecture/descriptions/` — e.g. the metadata model and filter query
conditions).

License: MIT (see LICENSE).
