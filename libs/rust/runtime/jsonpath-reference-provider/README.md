# dyn-rt-jsonpath-reference-provider

The **jsonpath reference provider** (ADR 0018/0019): an adapter crate implementing the [reference-router-kernel](../reference-router-kernel)'s `ReferenceProvider` port under db_type **`jsonpath`**. The router hands `find` the **entire raw cell markdown** (exactly like the md-router-kernel hands raw code to downstream kernels); this provider recognizes its **own** directive tag in that code and parses its own grammar:

````text
```toml dynrt.jsonpath-reference-provider.lookup
key = "$.refs.add"
```
````

The provider is a `JsonPathRegistry<Reference>` (from `dyn-rt-jsonpath`): register a JSONPath pattern → [`Reference`], and `find` matches the lookup `key` against the registered patterns via the lineage index. The pattern grammar belongs to `dyn-rt-jsonpath`; the router never sees any of it. A bespoke reference db (kafka events, a SQL table, …) is just another adapter crate implementing the same port under its own db_type — the router does not change.

## Usage

````rust
use std::sync::Arc;
use dyn_rt_jsonpath_reference_provider::JsonPathReferenceIndex;
use dyn_rt_reference_router_kernel::application::kernel::ReferenceRegistry;
use dyn_rt_reference_router_kernel::domain::kernel::Reference;

let index = Arc::new(JsonPathReferenceIndex::new());
index.register(
    "$.refs.add",
    Reference {
        kernel: Some("rust-fn".to_string()),
        code: Some("```toml dynrt.rust-fn-kernel.invoke\nfn_name = \"add\"\n...\n```\n".to_string()),
        ..Default::default()
    },
)?;

let registry = Arc::new(ReferenceRegistry::new());
registry.register_provider(index.clone()); // db_type "jsonpath"
````

`find(code)` takes the raw cell markdown and looks for the `dynrt.jsonpath-reference-provider.lookup` fence itself (spaced `dynrt.<key>` or url-like `?dynrt=<key>` info-string tags; toml primary, `json`/`yaml` via crate features).

## Layers

- `src/adapters/jsonpath_provider.rs` — `JsonPathReferenceIndex` (the port implementation). This crate is a pure adapter: the `ReferenceProvider` port and `Reference` type live in the reference-router-kernel domain.

## Tests

Data-driven suite in `tests/adapters/`, running `find` over the shared `.ipynb`
fixtures in `libs/testdata/jsonpath-reference-provider/` (full cells: router
snippets + the provider's own tag; also url-like/yaml variants). The router's
own fixtures live in `libs/testdata/reference-router-kernel/` — each crate
owns its testdata.
