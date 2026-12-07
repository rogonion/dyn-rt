# Examples — `jsonpath-reference-provider` (Rust)

Module crate: `dyn-rt-jsonpath-reference-provider` (`libs/rust/runtime/jsonpath-reference-provider`). The db_type **`jsonpath`** `ReferenceProvider` for the [reference-router-kernel](reference-router-kernel.md). The router hands `find` the **entire raw cell markdown**; this provider recognizes its own tag — `dynrt.jsonpath-reference-provider.lookup` — in that code and matches the `key` against registered `JsonPathRegistry` patterns via the lineage index.

Every snippet below was executed against the current code.

## Register patterns -> references, then find within raw cell markdown

````rust
use std::sync::Arc;
use dyn_rt_jsonpath_reference_provider::JsonPathReferenceIndex;
use dyn_rt_reference_router_kernel::domain::kernel::{Reference, ReferenceProvider};

let index = Arc::new(JsonPathReferenceIndex::new());
index
    .register(
        "$.refs.add",
        Reference {
            kernel: Some("rust-fn".to_string()),
            code: Some("```toml dynrt.rust-fn-kernel.invoke\nfn_name = \"add\"\n...\n```\n".to_string()),
            ..Default::default()
        },
    )
    .unwrap();
assert_eq!(index.keys(), vec!["$.refs.add".to_string()]);
assert_eq!(index.db_type(), "jsonpath");

// find() receives the ENTIRE raw cell markdown — router snippets included —
// and recognizes its OWN tag in it
let cell = "```toml dynrt.md-router-kernel.config\nname = \"reference-router\"\n```\n\n```toml dynrt.reference-router-kernel.lookup\nreference_db_type = \"jsonpath\"\nop = \"run\"\n```\n\n```toml dynrt.jsonpath-reference-provider.lookup\nkey = \"$.refs.add\"\n```\n";
let hit = index.find(cell).unwrap().unwrap();
assert_eq!(hit.kernel.as_deref(), Some("rust-fn"));

// unmatched key -> None; missing own tag -> the provider's own parse error
let other = cell.replace("$.refs.add", "$.refs.missing");
assert!(index.find(&other).unwrap().is_none());
assert!(index.find("no provider tag here\n").is_err());

// url-like info-string tag + yaml format work too
let yaml_cell = "```yaml?dynrt=jsonpath-reference-provider.lookup\nkey: \"$.refs.add\"\n```\n";
assert!(index.find(yaml_cell).unwrap().is_some());
````

## Plug into a reference-router-kernel registry

```rust
use std::sync::Arc;
use dyn_rt_jsonpath_reference_provider::JsonPathReferenceIndex;
use dyn_rt_reference_router_kernel::application::kernel::ReferenceRegistry;
use dyn_rt_reference_router_kernel::domain::kernel::Reference;

# let index = Arc::new(JsonPathReferenceIndex::new());
# index.register("$.refs.add", Reference { kernel: Some("rust-fn".to_string()), ..Default::default() }).unwrap();
let registry = Arc::new(ReferenceRegistry::new());
registry.register_provider(index.clone()); // answers to reference_db_type = "jsonpath"
assert_eq!(registry.db_types(), vec!["jsonpath".to_string()]);
```
