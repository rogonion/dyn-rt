# dyn-rt-schema

The schema module as **converter and validator registries keyed by JSONPath** (ADR 0014) — no schema entity tree. Both registries are path-notebook registries (ADR 0013): a `PathRegistry` of source references plus the notebook runtime that executes them. A `SchemaRuntime` (port, with default use cases) runs the entries for one concrete path — closest match first (exact > wildcard > descent > root-level), `try_all` to walk lesser matches, `all_matches` to aggregate validation errors, and an EXPLICIT default slot (`include_default`) that is never confused with `$`/`$[*]`. When no entry matches, the default TypeInfo converter/validator runs. Feature `rust-fn` wires the in-process rust-fn setup (`ComposedSchemaRuntime::with_fn`); feature `deser` adds text deserialization (serde json/yaml/toml) into reflect-able values — normalized into `serde_json::Value` by default, or the format's native tree (`serde_yaml::Value` / `toml::Value`) with the `native` flag. Facade: `dyn_rt::schema`.

```rust
use dyn_rt::notebook_runtime::adapters::block_on::block_on; // tests; or your own executor
use dyn_rt::rust_fn::{FnKernel, FnSource};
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
let mut converters = ComposedPathContentsService::new(kernel, FnKernel::new());
converters.register_ref("price", "$.price", fn_ref("to_cents", entity_map! {}), SetMode::FailIfExists)?;
let validators = ComposedPathContentsService::new(FnSource::new(), FnKernel::new());
let runtime = ComposedSchemaRuntime::new(Box::new(validators), Box::new(converters));

let path = dyn_rt::jsonpath::parse("$.price");
let converted = block_on(runtime.convert_at(&path, &box_reflect(1.5f64), &ConvertOptions::new()))?;
assert_eq!(converted.reflect_scalar_i64(), Some(150));
```

(needs facade features `schema-rust-fn` + `jsonpath-notebook`)

Full examples (registry matching, tree walks, deser): <https://github.com/rogonion/dyn-rt/blob/main/docs/examples/rust/schema.md>

Part of [dyn-rt](https://github.com/rogonion/dyn-rt). License: MIT (see LICENSE).
