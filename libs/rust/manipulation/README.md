# dyn-rt-manipulation

Dynamic manipulation of reflected data: `DynObject` (the entrypoint — borrowed-mut `new`, `read_only`, or `owned`) with `get` / `set` / `delete` / `for_each` at a JSONPath (string, parsed AST, or segment), plus `are_equal` deep comparison. Works on any `Reflect` type — `EntityMap`, native structs, `serde_json::Value` (feature `serde-json`), … Facade: `dyn_rt::manipulation`.

```rust
use dyn_rt::manipulation::DynObject;
use dyn_rt::reflect::{box_reflect, entity_map};

let mut doc = entity_map! {
    "ID" => vec![101i64, 102i64],
    "Address" => vec![entity_map! {
        "City" => vec!["Nairobi".to_string(), "Mombasa".to_string()],
    }],
};

let mut obj = DynObject::new(&mut doc);
assert_eq!(obj.get("$.ID[*]").unwrap().len(), 2);
assert_eq!(obj.get("$..City[*]").unwrap().len(), 2);
obj.set("$.ID[0]", &box_reflect(7i64)).unwrap(); // sync; no conversion — value applied as-is
obj.delete("$.ID[1]").unwrap();
```

Full examples (negative indexes, unions, for_each, complex pointer-nested structs): [docs example](../../../docs/examples/rust/manipulation.md). Note: on the `jupyter-server` branch manipulation does no conversion and has no schema dependency — conversion/validation is the schema layer's job (it wraps `set` with pre-converted values).

Part of [dyn-rt](https://github.com/rogonion/dyn-rt). License: MIT (see LICENSE).
