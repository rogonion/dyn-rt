# Examples — `schema` (Rust)

Module crate: `dyn-rt-schema` (`libs/rust/schema`), facade `dyn_rt::schema`.
Feature `schema` (in `default`); the fn wiring needs facade features
`schema-fn` (+ `path-notebook`, `jupyter-notebook-runtime-fn`); text
deserialization adapters need feature `deser`.

Per ADR 0014 the schema module has no entity tree: it is **converter and
validator registries keyed by JSONPath** — path-notebook registries (a
`PathRegistry` of references + the `ReferenceExecutor` that runs them), driven
through a `SchemaRuntime` port whose `validate_at` / `convert_at` use cases are
default methods on the port. Per ADR 0018 amendment 3, entries execute as
`execute_request` frames through the jupyter-notebook-runtime composed server
to the fn kernel — the absorbed Locator/KernelDispatcher/NotebookRuntime core
is gone. Matching is closest-first by path score (exact > wildcard > descent >
root-level); the explicit default slot runs only with `include_default`;
`try_all` walks lesser matches when a conversion fails.

All examples below drive the async use cases with jupyter-notebook-runtime's
std-only test `block_on`
(`dyn_rt::jupyter_notebook_runtime::adapters::block_on::block_on`); in a real
app you would use your own executor.

## Setup: the fn executor fixture

Every snippet below uses this fixture — a composed server whose provisioner
launches an `FnKernelBackend`, an in-program client over the hub, and a
`ChannelReferenceExecutor` (references execute as frames through the server):

```rust
use std::rc::Rc;
use dyn_rt::jupyter_notebook_runtime::adapters::block_on::block_on;
use dyn_rt::jupyter_notebook_runtime::adapters::client::InProgramClient;
use dyn_rt::jupyter_notebook_runtime::adapters::kernel::fn_backend::FnKernelBackend;
use dyn_rt::jupyter_notebook_runtime::adapters::server::{ComposedServer, InMemoryContents};
use dyn_rt::jupyter_notebook_runtime::async_trait;
use dyn_rt::jupyter_notebook_runtime::domain::client::ports::{KernelClient, SessionClient};
use dyn_rt::jupyter_notebook_runtime::domain::extensions::{FnHandler, FnRegistry};
use dyn_rt::jupyter_notebook_runtime::domain::kernel::{KernelBackend, KernelProvisioner, ProvisionerError};
use dyn_rt::jupyter_notebook_runtime::domain::models::{CreateSessionRequest, ExecutionContext, KernelSelection, KernelSpec};
use dyn_rt::jupyter_notebook_runtime::domain::wire::*;
use dyn_rt::path_notebook::adapters::ChannelReferenceExecutor;
use dyn_rt::path_notebook::domain::ReferenceExecutor;
use dyn_rt::reflect::{EntityMap, box_reflect, entity_map};

struct FnProvisioner { handlers: Vec<(&'static str, FnHandler)> }

#[async_trait(?Send)]
impl KernelProvisioner for FnProvisioner {
    async fn list_specs(&self) -> Result<Vec<KernelSpec>, ProvisionerError> {
        Ok(vec![KernelSpec { name: "dynrt-fn".into(), display_name: "dyn-rt fn".into(), language: "rust".into(), metadata: EntityMap::new() }])
    }
    async fn launch(&self, name: &str, _md: Option<EntityMap>) -> Result<Box<dyn KernelBackend>, ProvisionerError> {
        assert_eq!(name, "dynrt-fn");
        let backend = FnKernelBackend::new();
        for (slug, handler) in &self.handlers {
            backend.register_fn(slug, vec!["value".to_string()], handler.clone())
                .map_err(|e| ProvisionerError::Adapter(Box::new(e)))?;
        }
        Ok(Box::new(backend))
    }
}

/// one shared executor over a composed server running the fn kernel with `handlers`
fn fn_executor(handlers: Vec<(&'static str, FnHandler)>) -> Rc<dyn ReferenceExecutor> {
    let contents = Rc::new(InMemoryContents::new());
    contents.put("test.ipynb", box_reflect(entity_map! { "nbformat" => 4i64, NB_CELLS => Vec::<EntityMap>::new() }));
    let server = Rc::new(ComposedServer::new(Rc::new(FnProvisioner { handlers }), contents));
    let client = InProgramClient::over_server(server);
    let session = block_on(client.create_or_get_session(CreateSessionRequest {
        path: "test.ipynb".into(), name: None, session_type: None,
        kernel: KernelSelection { name: "dynrt-fn".into() },
    })).expect("session");
    let channel = block_on(client.connect_channels(&session.kernel.id)).expect("channel");
    let ctx = ExecutionContext { session_id: session.id, notebook_metadata: EntityMap::new(), cell_metadata: None };
    Rc::new(ChannelReferenceExecutor::new(channel, ctx))
}

fn fn_ref(slug: &str) -> EntityMap {
    entity_map! { "scheme" => "fn".to_string(), "fn" => slug.to_string() }
}
```

## Converter registry over the fn kernel

```rust
# // (setup fixture from above: fn_executor, fn_ref)
# use std::rc::Rc;
# use dyn_rt::jupyter_notebook_runtime::adapters::block_on::block_on;
# use dyn_rt::path::SetMode;
# use dyn_rt::path_notebook::adapters::ComposedPathNotebookRuntime;
# use dyn_rt::reflect::{Reflect, box_reflect};
# use dyn_rt::schema::ComposedSchemaRuntime;
# use dyn_rt::schema::{ConvertOptions, SchemaRuntime};
// a converter entry at $.price: dollars -> cents (fn registered in the kernel)
let to_cents: dyn_rt::jupyter_notebook_runtime::domain::extensions::FnHandler = Rc::new(|args| {
    let dollars = args.get("value").unwrap().reflect_scalar_f64().unwrap();
    Ok(dyn_rt::reflect::entity_map! { "value" => box_reflect((dollars * 100.0) as i64) })
});
let executor = fn_executor(vec![("to_cents", to_cents)]);
let mut converters = ComposedPathNotebookRuntime::new(executor.clone());
converters.register_ref("price", "$.price", fn_ref("to_cents"), SetMode::FailIfExists)?;
let validators = ComposedPathNotebookRuntime::new(executor.clone());
let runtime = ComposedSchemaRuntime::new(Box::new(validators), Box::new(converters));

let path = dyn_rt::path::parse("$.price");
let converted = block_on(runtime.convert_at(&path, &box_reflect(1.5f64), &ConvertOptions::new()))?;
assert_eq!(converted.reflect_scalar_i64(), Some(150));
```

Entry conventions: each entry runs with args `{value, path}`; a converter
returns `{value: converted}` (or the whole entity, read back from the reply's
`dynrt.result`), a validator returns `{valid: false, error: ...}` or the kernel
answers an error reply (collected as an error entry).

## Best match wins; `try_all` falls through; default is explicit

```rust
# // (setup fixture from above)
# use std::rc::Rc;
# use dyn_rt::jupyter_notebook_runtime::adapters::block_on::block_on;
# use dyn_rt::jupyter_notebook_runtime::domain::extensions::FnHandler;
# use dyn_rt::path::SetMode;
# use dyn_rt::path_notebook::adapters::ComposedPathNotebookRuntime;
# use dyn_rt::reflect::{Reflect, box_reflect, entity_map};
# use dyn_rt::schema::ComposedSchemaRuntime;
# use dyn_rt::schema::{ConvertOptions, SchemaRuntime};
# use dyn_rt::schema::SchemaError;
let double: FnHandler = Rc::new(|args| Ok(entity_map! { "value" => box_reflect(args.get("value").unwrap().reflect_scalar_i64().unwrap() * 2) }));
let triple: FnHandler = Rc::new(|args| Ok(entity_map! { "value" => box_reflect(args.get("value").unwrap().reflect_scalar_i64().unwrap() * 3) }));
let executor = fn_executor(vec![("double", double), ("triple", triple)]);
let mut converters = ComposedPathNotebookRuntime::new(executor.clone());
converters.register_ref("exact", "$.a.b", fn_ref("double"), SetMode::FailIfExists)?;
converters.register_ref("wild", "$.a.*", fn_ref("triple"), SetMode::FailIfExists)?;
let validators = ComposedPathNotebookRuntime::new(executor.clone());
let runtime = ComposedSchemaRuntime::new(Box::new(validators), Box::new(converters));

let path = dyn_rt::path::parse("$.a.b");
// best-scored entry (exact) runs: double(5) = 10
let got = block_on(runtime.convert_at(&path, &box_reflect(5i64), &ConvertOptions::new()))?;
assert_eq!(got.reflect_scalar_i64(), Some(10));

// no match + no default slot -> NoConverter
let err = block_on(runtime.convert_at(&dyn_rt::path::parse("$.x"), &box_reflect(1i64), &ConvertOptions::new().include_default(true))).unwrap_err();
assert!(matches!(err, SchemaError::NoConverter { .. }));
```

`try_all(true)` walks down to lesser matches when the best attempt fails;
otherwise the failure aggregates into `SchemaError::ConversionFailed` with the
attempt list. `ValidateOptions::all_matches(true)` runs every match and
aggregates errors into the outcome; no entries at all is vacuously valid.

## Tree walks dispatch the registry at each concrete path

`validate_tree` / `convert_tree` (`dyn_rt::schema::application`) walk collection
kinds statically and invoke `convert_at` / `validate_at` per concrete child
path — e.g. a `$..b` validator entry catches `$.a.b` during the walk:

```rust
# // (setup fixture from above)
# use dyn_rt::jupyter_notebook_runtime::adapters::block_on::block_on;
# use dyn_rt::jupyter_notebook_runtime::domain::extensions::FnHandler;
# use std::rc::Rc;
# use dyn_rt::path::SetMode;
# use dyn_rt::path_notebook::adapters::ComposedPathNotebookRuntime;
# use dyn_rt::reflect::{box_reflect, entity_map};
# use dyn_rt::schema::ComposedSchemaRuntime;
# use dyn_rt::schema::validate_tree;
# use dyn_rt::schema::{SchemaRuntime, ValidateOptions};
let non_negative: FnHandler = Rc::new(|args| {
    let value = args.get("value").unwrap().reflect_scalar_i64().unwrap();
    Ok(entity_map! { "valid" => box_reflect(value >= 0), "error" => box_reflect(format!("negative value {value}")) })
});
let executor = fn_executor(vec![("non_negative", non_negative)]);
let mut validators = ComposedPathNotebookRuntime::new(executor.clone());
validators.register_ref("b", "$..b", fn_ref("non_negative"), SetMode::FailIfExists)?;
let converters = ComposedPathNotebookRuntime::new(executor.clone());
let runtime = ComposedSchemaRuntime::new(Box::new(validators), Box::new(converters));

let data = entity_map! { "a" => entity_map! { "b" => box_reflect(-1i64) } };
let outcome = block_on(validate_tree(&runtime, &data, &dyn_rt::path::parse("$"), &ValidateOptions::new()))?;
assert!(!outcome.valid() && outcome.errors.len() == 1);
```

## Text deserialization + conversion (feature `deser`)

`dyn_rt::schema::deser::{from_json_str, from_yaml_str, from_toml_str}` parse text
into reflect-able values (serde_json::Value via reflect's serde-json adapter);
then `convert_at`/`convert_tree` run registry entries over them. See the
runnable `schema_deser` example (`packages/rust/dyn-rt/examples/schema_deser.rs`)
which converts all three formats into a typed struct through a root `$` entry.
