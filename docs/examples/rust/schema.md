# Examples — `schema` (Rust)

Module crate: `dyn-rt-schema` (`libs/rust/schema`), facade `dyn_rt::schema`.
Feature `schema` (in `default`); the in-process fn wiring needs feature
`schema-rust-fn` (+ `jsonpath-notebook`, `notebook-runtime`); text deserialization
adapters need feature `deser`.

Per ADR 0014 the schema module has no entity tree: it is **converter and
validator registries keyed by JSONPath** — jsonpath-notebook registries (a
`PathRegistry` of source references + the executing notebook runtime), driven
through a `SchemaRuntime` port whose `validate_at` / `convert_at` use cases are
default methods on the port. Matching is closest-first by path score (exact >
wildcard > descent > root-level); the explicit default slot runs only with
`include_default`; `try_all` walks lesser matches when a conversion fails.

All examples below drive the async use cases with notebook-runtime's std-only
test `block_on` (`dyn_rt::notebook_runtime::adapters::block_on::block_on`); in a
real app you would use your own executor.

## Converter registry over the rust-fn backend

```rust
use dyn_rt::notebook_runtime::adapters::block_on::block_on;
use dyn_rt::rust_fn::FnSource;
use dyn_rt::notebook_runtime::adapters::runtimes::{fn_ref, handler};
use dyn_rt::jsonpath::SetMode;
use dyn_rt::jsonpath_notebook::ComposedPathContentsService;
use dyn_rt::reflect::{Reflect, box_reflect, entity_map};
use dyn_rt::schema::ComposedSchemaRuntime;
use dyn_rt::schema::{ConvertOptions, SchemaRuntime};

// a converter entry at $.price: dollars -> cents
let kernel = FnSource::new().register(
    "to_cents",
    &["value"],
    handler(|_ctx, args| {
        let dollars = args.get("value").unwrap().reflect_scalar_f64().unwrap();
        Ok(entity_map! { "value" => box_reflect((dollars * 100.0) as i64) })
    }),
);
let mut converters = ComposedPathContentsService::new(kernel, dyn_rt::rust_fn::FnKernel::new());
converters.register_ref("price", "$.price", fn_ref("to_cents", entity_map! {}), SetMode::FailIfExists)?;
let validators = ComposedPathContentsService::new(FnSource::new(), dyn_rt::rust_fn::FnKernel::new());
let runtime = ComposedSchemaRuntime::new(Box::new(validators), Box::new(converters));

let path = dyn_rt::jsonpath::parse("$.price");
let converted = block_on(runtime.convert_at(&path, &box_reflect(1.5f64), &ConvertOptions::new()))?;
assert_eq!(converted.reflect_scalar_i64(), Some(150));
```

Entry conventions: each entry runs with args `{value, path}`; a converter
returns `{value: converted}` (or the whole entity), a validator returns
`{valid: false, error: ...}` or `Err` when the value is invalid.

## Best match wins; `try_all` falls through; default is explicit

```rust
# use dyn_rt::notebook_runtime::adapters::block_on::block_on;
# use dyn_rt::rust_fn::FnSource;
use dyn_rt::notebook_runtime::adapters::runtimes::{fn_ref, handler};
# use dyn_rt::jsonpath::SetMode;
# use dyn_rt::jsonpath_notebook::ComposedPathContentsService;
# use dyn_rt::reflect::{Reflect, box_reflect, entity_map};
# use dyn_rt::schema::ComposedSchemaRuntime;
# use dyn_rt::schema::{ConvertOptions, SchemaRuntime};
# use dyn_rt::schema::SchemaError;
# let double = handler(|_ctx, args: &dyn_rt::reflect::EntityMap| {
#     let v = args.get("value").unwrap().reflect_scalar_i64().unwrap();
#     Ok(entity_map! { "value" => box_reflect(v * 2) })
# });
# let triple = handler(|_ctx, args: &dyn_rt::reflect::EntityMap| {
#     let v = args.get("value").unwrap().reflect_scalar_i64().unwrap();
#     Ok(entity_map! { "value" => box_reflect(v * 3) })
# });
# let kernel = FnSource::new().register("double", &["value"], double).register("triple", &["value"], triple);
// exact beats wildcard: $.a.b runs "double" (10), not "triple" (15)
let mut converters = ComposedPathContentsService::new(kernel, dyn_rt::rust_fn::FnKernel::new());
converters.register_ref("exact", "$.a.b", fn_ref("double", entity_map! {}), SetMode::FailIfExists)?;
converters.register_ref("wild", "$.a.*", fn_ref("triple", entity_map! {}), SetMode::FailIfExists)?;
let validators = ComposedPathContentsService::new(FnSource::new(), dyn_rt::rust_fn::FnKernel::new());
let runtime = ComposedSchemaRuntime::new(Box::new(validators), Box::new(converters));

let path = dyn_rt::jsonpath::parse("$.a.b");
let got = block_on(runtime.convert_at(&path, &box_reflect(5i64), &ConvertOptions::new()))?;
assert_eq!(got.reflect_scalar_i64(), Some(10));

// no entry at $.x and no default slot set -> NoConverter
let err = block_on(runtime.convert_at(&dyn_rt::jsonpath::parse("$.x"), &box_reflect(1i64), &ConvertOptions::new().include_default(true))).err().unwrap();
assert!(matches!(err, SchemaError::NoConverter { .. }));
```

## Validators: `validate_at` + the tree walk

```rust
# use dyn_rt::notebook_runtime::adapters::block_on::block_on;
# use dyn_rt::rust_fn::FnSource;
use dyn_rt::notebook_runtime::adapters::runtimes::{fn_ref, handler};
# use dyn_rt::jsonpath::SetMode;
# use dyn_rt::jsonpath_notebook::ComposedPathContentsService;
# use dyn_rt::reflect::{Reflect, box_reflect, entity_map};
# use dyn_rt::schema::ComposedSchemaRuntime;
# use dyn_rt::schema::{validate_tree, ValidateOptions};
# use dyn_rt::schema::SchemaRuntime;
// a validator at $..b (descent): value must be >= 0
let kernel = FnSource::new().register(
    "non_negative",
    &["value"],
    handler(|_ctx, args| {
        let v = args.get("value").unwrap().reflect_scalar_i64().unwrap();
        Ok(entity_map! { "valid" => box_reflect(v >= 0) })
    }),
);
let mut validators = ComposedPathContentsService::new(kernel, dyn_rt::rust_fn::FnKernel::new());
validators.register_ref("b", "$..b", fn_ref("non_negative", entity_map! {}), SetMode::FailIfExists)?;
let converters = ComposedPathContentsService::new(FnSource::new(), dyn_rt::rust_fn::FnKernel::new());
let runtime = ComposedSchemaRuntime::new(Box::new(validators), Box::new(converters));

// the static walk over collection kinds dispatches the registry at each
// concrete path: {a: {b: -1}} -> one error at $.a.b
let data = entity_map! { "a" => entity_map! { "b" => box_reflect(-1i64) } };
let root = dyn_rt::jsonpath::parse("$");
let outcome = block_on(validate_tree(&runtime, &data, &root, &ValidateOptions::new()))?;
assert!(!outcome.valid());
assert_eq!(outcome.errors.len(), 1);
```

## Default TypeInfo converter/validator (no registry entry)

```rust
use dyn_rt::reflect::{Reflect, box_reflect, type_info};
use dyn_rt::schema::{convert_by_type_info, validate_by_type_info};

// scalar coercions ported from go-json; used by manipulation's set when no
// runtime/entry matches
let n = convert_by_type_info(&box_reflect("42".to_string()), type_info::<i64>())?;
assert_eq!(n.reflect_scalar_i64(), Some(42));
assert!(validate_by_type_info(&box_reflect(1i64), type_info::<i64>(), "$.a").is_ok());
```

## Text deserialization (feature `deser`)

```rust
use dyn_rt::schema::deser::{from_json_str, from_toml_str, from_yaml_str};

let parsed = from_json_str(r#"{"a": 1, "b": "x"}"#).unwrap(); // Box<dyn Reflect>
// yaml/toml take a `native` flag: false (default) normalizes into
// serde_json::Value so all formats share one tree; true keeps the format's
// own tree (serde_yaml::Value / toml::Value), e.g. a TOML datetime stays a
// real datetime instead of toml's opaque marker map in the json tree:
let yaml = from_yaml_str("a: 1\n", false).unwrap(); // serde_json::Value tree
let toml_native = from_toml_str("d = 1979-05-27\n", true).unwrap(); // toml::Value tree
// convert/validate the parsed value via the registry use cases above
```

A runnable version of the deser step lives at
`packages/rust/dyn-rt/examples/schema_deser.rs`:
`cargo run -p dyn-rt --example schema_deser --features deser`.
