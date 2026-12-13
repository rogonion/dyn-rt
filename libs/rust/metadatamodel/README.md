# dyn-rt-metadatamodel

The metadata model as an extensible `EntityMap` tree on top of the dynamic layer (props may hold any reflected value, e.g. hook references with real functions — not just JSON; every node carries the mandatory `group:depth` record, root = 0, enforced at entry points), with subdomains: `core` (model vocabulary, `<section>:<key>` props, canonical bracket-form `group:path_key` templates, post-processing `data_path`/`schema_path`, cardinality single/array), `address` (node ids `<depth>.<key>` and the flattened RowKey grammar `'2.Lat'='1.Geo'@0`; find/walk by id, linear dive, cursor moves), `fieldcolumns` (fields as table columns keyed by RowKey), `database` (table-collection columns keyed by RowKey + `FieldValue`), `iter`, `filter` (query conditions), `flattener` / `unflattener` (nested data <-> `rows::RowTable`), `groupindex` (instance/signature machinery), `rows` (the row-map table: `RowTable`, 2D converters, streaming writer/reader). Facade: `dyn_rt::metadatamodel`.

```rust
use dyn_rt_metadatamodel::core;
use dyn_rt_reflect::entity_map;

let model = entity_map! {
    core::props::GROUP_PATH_KEY => "$".to_string(),
    core::FIELDS_KEY => vec![entity_map! {
        "ID" => vec![entity_map! {
            core::props::GROUP_PATH_KEY => "$['group:fields'][*]['ID'][*]".to_string(),
        }],
    }],
};

// template -> actual path to data:
let path = core::data_path("$['group:fields'][*]['ID'][*]", &[], core::Cardinality::Array).unwrap();
assert_eq!(path, "$.ID[0]");
```

Full examples (all subdomains, mixed single/array cardinality, flatten/unflatten roundtrip, filter query conditions): `docs/examples/rust/metadatamodel.md` on `main` — plus the long-form model + query-condition JSON in `docs/architecture/descriptions/metadatamodel.md` on `main`.

Branch note (`jupyter-server`): this module is schema-free — the optional `SchemaRuntime` integration (converter/validator references on extracted columns, runtime-guided `set`) is dropped completely; conversion and validation of data live in the runtime kernel stack (`dyn-rt-stack` + key-router/fn/manipulation kernels), not in shape modules.

Part of [dyn-rt](https://github.com/rogonion/dyn-rt). License: MIT (see LICENSE).
