# Examples — `md-directive-old` (Rust, QUARANTINED predecessor)

Module crate: `dyn-rt-md-directives` (`libs/rust/runtime/md-directives`). The
**generic dyn-rt markdown-directive machinery** (ADR 0018/0019): code cells are
markdown, and a fenced block whose info string carries a URI-like
`dynrt.<domain>[/path][?query]` tag (spaced ` ```toml dynrt.<key> ` or
url-like ` ```toml?dynrt=<key> `) is a _directive_. The code-block type
token is REQUIRED and free-form (the directive's backing language/format —
`toml`/`json`/`yaml` usual) and doubles as a search dimension. The crate knows
nothing about any specific kernel's directive — each kernel defines its own
payload shape; this module provides the grammar, extraction into a stateful
`DirectiveManager`, and the serde adapter (`adapters::directive_serde`, the
only place the toml/json/yaml crates are imported — features `toml` default,
`json`, `yaml`).

Every snippet below was executed against the current code.

## Extract directives from a code cell; query the manager

````rust
use dyn_rt_md_directives::application::{DirectiveManager, extract_directives};
use dyn_rt_md_directives::domain::DirectiveQuery;

let code = "```toml dynrt.md-router-kernel.config?op=run\nname = \"echo\"\n```\n\n```json?dynrt=jsonpath-reference-provider.lookup\n{\"key\": \"$.refs.add\"}\n```\n";

let manager = DirectiveManager::from_code(code).unwrap();
assert_eq!(manager.len(), 2);

// exact domain (first hit)
let config = manager.get("md-router-kernel.config").unwrap();
assert_eq!(config.format, "toml");
assert_eq!(config.key.param("op"), Some("run"));

// structured query: domain prefix + format + query param compose
let hits: Vec<_> = manager
    .search(&DirectiveQuery::new().domain_prefix("md-router-kernel").format("toml").param("op", Some("run")))
    .collect();
assert_eq!(hits.len(), 1);

// format as a search dimension, and Iterator HOFs (filter/map/count/find/next)
let json_only: Vec<_> = manager.by_format("json").collect();
assert_eq!(json_only.len(), 1);
assert_eq!(manager.iter().filter(|d| d.format == "toml").count(), 1);
assert_eq!(manager.iter().find(|d| d.key.domain == "jsonpath-reference-provider.lookup").map(|d| d.format.as_str()), Some("json"));
````

## Cast a payload into a typed shape (your own def type) and back

````rust
use dyn_rt_md_directives::adapters::directive_serde::{DirectiveExt, extract_first, fence_of};
use dyn_rt_md_directives::application::DirectiveManager;
use dyn_rt_md_directives::domain::DirectiveKey;
use serde::{Deserialize, Serialize};

// each kernel defines its OWN directive shape — this one stands in for
// md-router-kernel's DirectiveKernelRequest
#[derive(Debug, PartialEq, Serialize, Deserialize)]
struct KernelConfig {
    name: String,
    #[serde(default)]
    tags: Vec<String>,
}

let key = DirectiveKey::parse("md-router-kernel.config").unwrap();

// typed -> directive markdown (spaced tag form; fence_url_of for `?dynrt=`)
let cfg = KernelConfig { name: "rust-fn".to_string(), tags: vec!["fn".to_string()] };
let fence = fence_of(&key, &cfg, "toml").unwrap();
assert_eq!(fence, "```toml dynrt.md-router-kernel.config\nname = \"rust-fn\"\ntags = [\"fn\"]\n```\n");

// markdown -> manager -> typed (cast; `as` is a keyword, so `cast`)
let manager = DirectiveManager::from_code(&fence).unwrap();
let back: KernelConfig = manager.get("md-router-kernel.config").unwrap().cast().unwrap();
assert_eq!(back, cfg);

// first exact-domain directive cast to T, None when absent
let hit: Option<KernelConfig> = extract_first(&manager, "md-router-kernel.config").unwrap();
assert!(hit.is_some());
````

## Compose a whole code cell with `DirectiveCell` (round-trip)

```rust
use dyn_rt_md_directives::adapters::directive_serde::{DirectiveCell, DirectiveExt};
use dyn_rt_md_directives::application::DirectiveManager;
use dyn_rt_md_directives::domain::DirectiveKey;

let cell = DirectiveCell::new()
    .add(
        DirectiveKey::parse("md-router-kernel.config").unwrap(),
        "toml",
        &serde_json::json!({"name": "echo"}), // any Serialize — format token says how
    )
    .unwrap()
    .add_raw(
        DirectiveKey::parse("rust-fn-kernel.invoke").unwrap(),
        "toml",
        "fn_name = \"compute\"\n",
    );
let markdown = cell.to_markdown();

// parse the composed cell back and query it
let manager = DirectiveManager::from_code(&markdown).unwrap();
assert_eq!(manager.len(), 2);
assert_eq!(manager.by_format("toml").count(), 2);
let invoke = manager.get("rust-fn-kernel.invoke").unwrap();
assert_eq!(invoke.value, "fn_name = \"compute\"");
```

## The tag grammar (what counts as a directive)

```rust
use dyn_rt_md_directives::domain::{parse_code_info, DirectiveKey};

// spaced form: type token + dynrt.<domain>[/path][?query]
assert_eq!(
    parse_code_info("toml dynrt.md-router-kernel.config?op=run").map(|(f, k)| (f, k.to_tag_string())),
    Some(("toml".to_string(), "md-router-kernel.config?op=run".to_string()))
);
// url-like form
assert_eq!(
    parse_code_info("json?dynrt=jsonpath-reference-provider.lookup").map(|(f, k)| (f, k.domain)),
    Some(("json".to_string(), "jsonpath-reference-provider.lookup".to_string()))
);
// the type token is REQUIRED: a bare dynrt fence is NOT a directive
assert!(parse_code_info("dynrt.a.b").is_none());
// plain fences are not directives
assert!(parse_code_info("rust").is_none());
// invalid keys (empty domain label, empty path segment) are not directives
assert!(DirectiveKey::parse("bad..").is_none());
assert!(DirectiveKey::parse("a//b").is_none());
```
