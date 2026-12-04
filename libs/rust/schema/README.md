# dyn-rt-schema

The schema module as **converter and validator registries keyed by JSONPath** (ADR 0014) — no schema entity tree. Both registries are path-notebook registries (ADR 0013): a `PathRegistry` of locator references plus the notebook runtime that executes them. A `SchemaRuntime` (port, with default use cases) runs the entries for one concrete path — closest match first (exact > wildcard > descent > root-level), `try_all` to walk lesser matches, `all_matches` to aggregate validation errors, and an EXPLICIT default slot (`include_default`) that is never confused with `$`/`$[*]`. When no entry matches, the default TypeInfo converter/validator runs. Feature `fn` wires the in-process fn-kernel setup (`ComposedSchemaRuntime::with_fn_kernel`); feature `deser` adds text deserialization (serde json/yaml/toml) into reflect-able values. Facade: `dyn_rt::schema`.

```rust
use dyn_rt::notebook_runtime::adapters::block_on::block_on; // tests; or your own executor
use dyn_rt::fn_backend::FnKernel;
use dyn_rt::notebook_runtime::adapters::runtimes::{fn_ref, handler};
use dyn_rt::path::SetMode;
use dyn_rt::path_notebook::adapters::registry::composed::ComposedPathNotebookRuntime;
use dyn_rt::reflect::{Reflect, box_reflect, entity_map};
use dyn_rt::schema::adapters::runtime::composed::ComposedSchemaRuntime;
use dyn_rt::schema::domain::{ConvertOptions, SchemaRuntime};

// a converter entry at $.price: dollars -> cents
let kernel = FnKernel::new().register(
    "to_cents",
    &["value"],
    handler(|_ctx, args| {
        let dollars = args.get("value").unwrap().reflect_scalar_f64().unwrap();
        Ok(entity_map! { "value" => box_reflect((dollars * 100.0) as i64) })
    }),
);
let mut converters = ComposedPathNotebookRuntime::with_fn_kernel(kernel);
converters.register_ref("price", "$.price", fn_ref("to_cents", entity_map! {}), SetMode::FailIfExists)?;
let validators = ComposedPathNotebookRuntime::with_fn_kernel(FnKernel::new());
let runtime = ComposedSchemaRuntime::new(Box::new(validators), Box::new(converters));

let path = dyn_rt::path::parse("$.price");
let converted = block_on(runtime.convert_at(&path, &box_reflect(1.5f64), &ConvertOptions::new()))?;
assert_eq!(converted.reflect_scalar_i64(), Some(150));
```

(needs facade features `schema-fn` + `path-notebook`)

Full examples (registry matching, tree walks, deser): <https://github.com/rogonion/dyn-rt/blob/main/docs/examples/rust/schema.md>

Part of [dyn-rt](https://github.com/rogonion/dyn-rt). License: MIT (see LICENSE).
