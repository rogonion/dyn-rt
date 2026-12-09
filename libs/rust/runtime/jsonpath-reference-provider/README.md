# dyn-rt-jsonpath-reference-provider

The db_type `jsonpath` [`ReferenceProvider`] for the
[reference-router-kernel](../reference-router-kernel). The router hands `find`
the ENTIRE RAW cell markdown (exactly like the md-router-kernel hands raw code
to downstream kernels); this provider recognizes its OWN tag in that code and
parses its own grammar — a table with a `key` JSONPath:

```toml
# dynrt.jsonpath-reference-provider.lookup — the provider's own tag
key = "$.refs.add"
```

Naming note: the tag is namespaced under the PROVIDER's own name, NOT under
`dynrt.reference-router-kernel.lookup.*` — the router owns only
`dynrt.reference-router-kernel.lookup` itself. A db_type label like `jsonpath`
describes a key FORMAT, and different providers can serve the same format in
different contexts, so the provider labels itself.

Features:

- `JsonPathReferenceIndex`: a `JsonPathRegistry<Reference>` — register a JSONPath pattern → `Reference`, and `find` matches the lookup `key` against the registered patterns via the lineage index (the pattern grammar belongs to `dyn-rt-jsonpath`; the router never sees any of this)
- implements the `ReferenceProvider` port (`db_type() == "jsonpath"`) from the reference-router-kernel domain, so it plugs into any `ReferenceRegistry`
- pure adapter crate: a bespoke reference db (kafka events, a SQL table, …) is another adapter crate implementing the same port under its own db_type — the router does not change

Use cases:

- key → code/cell lookup: register `$.refs.add` → a `Reference` carrying inline code or notebook+cell_id, then a cell's lookup snippet resolves it
- the schema layer's path-keyed validators/converters build on this provider
- any JSONPath-keyed registry surfaced through the reference router

## Contents

- **adapters**
  - [`src/adapters/jsonpath_provider.rs`](#srcadaptersjsonpath_providerrs) — `LOOKUP_KEY`, `JsonPathReferenceIndex`

## `src/adapters/jsonpath_provider.rs`

The jsonpath provider itself.

### `LOOKUP_KEY`

- represents: the provider's own directive tag (without the `dynrt.` prefix): `jsonpath-reference-provider.lookup` — fenced as ` ```toml dynrt.jsonpath-reference-provider.lookup `

### `JsonPathReferenceIndex`

- represents: the jsonpath provider — `db_type() == "jsonpath"`, wrapping a `Mutex<JsonPathRegistry<Reference>>`
- methods: `new()`, `register(pattern, reference)` (pattern parsed via `dyn-rt-jsonpath`; `SetMode::FailIfExists`), `keys() -> Vec<String>` (canonical pattern names, sorted)
- `find(code)` behavior: extract the raw cell's directives, find the provider's OWN tag, parse its payload (toml primary, json/yaml secondary) into a table with a string `key`, match the key against the registered patterns via `registry.lineage().matching(...)`, and return the first hit's `Reference` — `Ok(None)` when nothing matches, `LookupParse` when the provider tag or `key` is missing

#### example(s)

```rust
use dyn_rt_jsonpath_reference_provider::{JsonPathReferenceIndex, LOOKUP_KEY};
use dyn_rt_reference_router_kernel::domain::kernel::{Reference, ReferenceProvider};
use dyn_rt_reference_router_kernel::error::ReferenceRouterError;

assert_eq!(LOOKUP_KEY, "jsonpath-reference-provider.lookup");

let index = JsonPathReferenceIndex::new();
assert_eq!(index.db_type(), "jsonpath");

index
    .register(
        "$.refs.add",
        Reference {
            kernel: Some("rust-fn".to_string()),
            code: Some("fn_name = \"add\"".to_string()),
            ..Default::default()
        },
    )
    .unwrap();
assert_eq!(index.keys(), vec!["$.refs.add".to_string()]);

// a cell carries the router's lookup snippet AND the provider's own tag;
// find() reads only the provider's tag out of the raw markdown
const F: &str = "\u{60}\u{60}\u{60}"; // three backticks, escaped so this doc's fences stay intact
let cell = format!(
    "{F}toml dynrt.reference-router-kernel.lookup\nreference_db_type = \"jsonpath\"\n{F}\n\n{F}toml dynrt.jsonpath-reference-provider.lookup\nkey = \"$.refs.add\"\n{F}\n"
);
let found = index.find(&cell).unwrap().unwrap();
assert_eq!(found.kernel.as_deref(), Some("rust-fn"));
assert!(found.code.is_some());

// unknown key -> Ok(None); missing provider tag -> LookupParse
let other = format!("{F}toml dynrt.jsonpath-reference-provider.lookup\nkey = \"$.refs.nope\"\n{F}\n");
assert!(index.find(&other).unwrap().is_none());
assert!(matches!(
    index.find("no directives here"),
    Err(ReferenceRouterError::LookupParse { .. })
));

// wildcard patterns work through the lineage index
let wild = JsonPathReferenceIndex::new();
wild.register(
    "$.refs.*",
    Reference {
        kernel: Some("echo".to_string()),
        code: Some("hello".to_string()),
        ..Default::default()
    },
)
.unwrap();
let any = format!("{F}toml dynrt.jsonpath-reference-provider.lookup\nkey = \"$.refs.anything\"\n{F}\n");
assert_eq!(wild.find(&any).unwrap().unwrap().kernel.as_deref(), Some("echo"));
```
