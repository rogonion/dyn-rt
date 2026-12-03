# dyn-rt-schema

The schema module as **converter and validator registries keyed by JSONPath** (ADR 0014, role split per ADR 0018 amendment 5) — no schema entity tree. Both registries are path-notebook registries (ADR 0013): a `PathRegistry` of references plus the `ReferenceExecutor` that executes them. A `SchemaRuntime` (port, with default use cases) runs the entries for one concrete path — closest match first (exact > wildcard > descent > root-level), `try_all` to walk lesser matches, `all_matches` to aggregate validation errors, and an EXPLICIT default slot (`include_default`) that is never confused with `$`/`$[*]`. When no entry matches, the default TypeInfo converter/validator runs (the local fallback in `application/kernel/`). Feature `deser` adds text deserialization (serde json/yaml/toml) into reflect-able values. Facade: `dyn_rt::schema`.

Layout mirrors the jupyter-notebook-runtime roles: `domain/reference` (entry contract + `SchemaError`), `domain/server` (`SchemaProvider`), `domain/client` (`SchemaRuntime` use cases), `domain/kernel` (per-entry execution), `application/client` (tree walks), `application/kernel` (TypeInfo fallback), `adapters/server` (composed runtime), `adapters/client` (deser).

**Local vs remote execution is one adapter choice**: entries execute through the registries' `ReferenceExecutor`. Plug a `ChannelReferenceExecutor` (frames through the jupyter-notebook-runtime server to a kernel — remote) or a `LocalReferenceExecutor` (direct in-process `FnRegistry` call — local, no frames); schema code is identical either way.

```rust
// entries execute through the composed server's fn kernel: build the server
// with a provisioner launching FnKernelBackend, connect a client channel, and
// wrap it in a ChannelReferenceExecutor — see docs/examples/rust/schema.md
// for the full setup.
let executor: Rc<dyn ReferenceExecutor> = /* ChannelReferenceExecutor over the channel */;
let mut converters = ComposedPathNotebookRuntime::new(executor.clone());
converters.register_ref(
    "price",
    "$.price",
    entity_map! { REFERENCE_SCHEME => "fn".to_string(), REF_FN => "to_cents".to_string() },
    SetMode::FailIfExists,
)?;
let validators = ComposedPathNotebookRuntime::new(executor.clone());
let runtime = ComposedSchemaRuntime::new(Box::new(validators), Box::new(converters));

let path = dyn_rt::path::parse("$.price");
let converted = block_on(runtime.convert_at(&path, &box_reflect(1.5f64), &ConvertOptions::new()))?;
assert_eq!(converted.reflect_scalar_i64(), Some(150));
```

(needs facade features `schema-fn` + `path-notebook`; the fn kernel registers `to_cents` in-program via `FnRegistry`)

Full examples (registry matching, tree walks, deser): <https://github.com/rogonion/dyn-rt/blob/main/docs/examples/rust/schema.md>

Part of [dyn-rt](https://github.com/rogonion/dyn-rt). License: MIT (see LICENSE).
