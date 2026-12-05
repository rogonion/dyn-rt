# dyn-rt-metadatamodel

The metadata model as an extensible `EntityMap` tree on top of the dynamic layer (props may hold any reflected value, e.g. hook references with real functions — not just JSON), with subdomains: `core` (model vocabulary, `<section>:<key>` props, path-template post-processing `data_path`/`schema_path`, cardinality single/array), `fieldcolumns`, `database`, `iter`, `filter` (query conditions), `flattener` / `unflattener` (nested data <-> 2D table), `groupindex`, `address` (node ids `<depth>.<key>` + find/walk by id, linear dive, cursor moves). Facade: `dyn_rt::metadatamodel`.

```rust
use dyn_rt::metadatamodel::core;
use dyn_rt::reflect::entity_map;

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

Full examples (all subdomains, mixed single/array cardinality, flatten/unflatten roundtrip, filter query conditions): <https://github.com/rogonion/dyn-rt/blob/main/docs/examples/rust/metadatamodel.md> — plus the long-form model + query-condition JSON in `docs/architecture/descriptions/metadatamodel.md`.

Part of [dyn-rt](https://github.com/rogonion/dyn-rt). License: MIT (see LICENSE).
