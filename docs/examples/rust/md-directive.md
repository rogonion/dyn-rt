# Examples — `md-directive` (Rust)

Module crate: `dyn-rt-md-directive` (`libs/rust/runtime/md-directive`). The
generic markdown-directive machinery, scheme-agnostic: a fenced block whose
info string is `<format> <absolute-URI>` (spaced) or `<format>?<absolute-URI>`
(url-like) is a directive. The URI (parsed by `dyn-rt-uri`, RFC 3986) is the
request line; the format token is the body's content type (required — that's
what marks the fence as a directive); the literal is the optional body
(`None` = pure-URI directive). No `dynrt` declarations of its own.

Every snippet below was executed against the current code.

## Extract directives from a code cell; query Iterator-first

````rust
use dyn_rt_md_directive::application::Directives;
use dyn_rt_md_directive::domain::DirectiveQuery;

let code = "```toml dynrt://md-router-kernel/config?op=run\nname = \"rust-fn\"\n```\n\n```text dynrt://reference-router-kernel/lookup?op=resolve\n```\n\n```text mailto:ada@example.com\n```\n";
let set = Directives::from_code(code).unwrap();
assert_eq!(set.len(), 3);

// every query returns a lazy DirectiveIter — Iterator HOFs apply directly
assert_eq!(set.by_scheme("dynrt").count(), 2);
assert_eq!(set.with_body(false).count(), 2); // the pure-URI ones
let hit = set
    .search(&DirectiveQuery::new().scheme("dynrt").param("op", Some("resolve")))
    .next()
    .unwrap();
assert_eq!(hit.uri.to_uri_string(), "dynrt://reference-router-kernel/lookup?op=resolve");
assert!(!hit.has_body());

// get(uri): first target match (scheme+authority+path; query/body are data)
let cfg = set.get("dynrt://md-router-kernel/config").unwrap();
assert_eq!(cfg.body.as_deref(), Some("name = \"rust-fn\""));
````

## Any scheme tags — https / mailto work as pure-URI directives

````rust
use dyn_rt_md_directive::application::extract;
use dyn_rt_md_directive::domain::parse_code_info;

// the info-string grammar: required format token + absolute URI
assert_eq!(
    parse_code_info("toml dynrt://a/b?op=run").map(|(f, u)| (f, u.to_uri_string())),
    Some(("toml".to_string(), "dynrt://a/b?op=run".to_string()))
);
assert_eq!(
    parse_code_info("json?https://example.com/api/status").map(|(f, u)| (f, u.scheme)),
    Some(("json".to_string(), "https".to_string()))
);
// a bare URI fence (no format token) and plain fences are NOT directives
assert!(parse_code_info("dynrt://a/b").is_none());
assert!(parse_code_info("rust").is_none());

let set = extract("```json https://example.com/api/status\n```\n```text mailto:ada@example.com\n```\n").unwrap();
let uris: Vec<String> = set.iter().map(|d| d.uri.to_uri_string()).collect();
assert_eq!(uris, vec!["https://example.com/api/status", "mailto:ada@example.com"]);
assert!(set.iter().all(|d| !d.has_body()));
````

## Cast a body into a typed shape (your own def type) and back

````rust
use dyn_rt_md_directive::adapters::directive_serde::{DirectiveCell, DirectiveExt, extract_first, fence_of};
use dyn_rt_md_directive::application::Directives;
use dyn_rt_uri::application::parse as parse_uri;
use serde::{Deserialize, Serialize};

#[derive(Debug, PartialEq, Serialize, Deserialize)]
struct KernelConfig {
    name: String,
    #[serde(default)]
    tags: Vec<String>,
}

let uri = match parse_uri("dynrt://md-router-kernel/config").unwrap() {
    dyn_rt_uri::domain::UriReference::Absolute(u) => u,
    _ => panic!(),
};

// typed -> fence markdown
let cfg = KernelConfig { name: "rust-fn".to_string(), tags: vec!["fn".to_string()] };
let fence = fence_of(&uri, &cfg, "toml").unwrap();
assert_eq!(fence, "```toml dynrt://md-router-kernel/config\nname = \"rust-fn\"\ntags = [\"fn\"]\n```\n");

// markdown -> Directives -> typed (cast; `as` is a keyword, so `cast`)
let set = Directives::from_code(&fence).unwrap();
let back: KernelConfig = set.get("dynrt://md-router-kernel/config").unwrap().cast().unwrap();
assert_eq!(back, cfg);
let hit: Option<KernelConfig> = extract_first(&set, "dynrt://md-router-kernel/config").unwrap();
assert!(hit.is_some());

// pure-URI directives: cast is a NoBody error, but the URI (incl. query) is usable
let set = Directives::from_code("```text dynrt://h/lookup?op=resolve\n```\n").unwrap();
let d = set.get("dynrt://h/lookup").unwrap();
assert!(d.cast::<KernelConfig>().is_err());
assert_eq!(d.uri.query.as_deref(), Some("op=resolve"));
````

## Compose a whole code cell with `DirectiveCell` (round-trip)

```rust
use dyn_rt_md_directive::adapters::directive_serde::DirectiveCell;
use dyn_rt_md_directive::application::Directives;
use dyn_rt_uri::application::parse as parse_uri;

let u = |raw: &str| match parse_uri(raw).unwrap() {
    dyn_rt_uri::domain::UriReference::Absolute(u) => u,
    _ => panic!(),
};
let cell = DirectiveCell::new()
    .add(u("dynrt://md-router-kernel/config"), "toml", &serde_json::json!({"name": "echo"}))
    .unwrap()
    .add_raw(u("dynrt://rust-fn-kernel/invoke"), "toml", "fn_name = \"compute\"\n")
    .add_pure(u("mailto:ada@example.com"), "text");
let markdown = cell.to_markdown();

let set = Directives::from_code(&markdown).unwrap();
assert_eq!(set.len(), 3);
assert_eq!(set.by_format("toml").count(), 2);
assert_eq!(set.with_body(false).count(), 1);
assert_eq!(
    set.get("dynrt://rust-fn-kernel/invoke").unwrap().body.as_deref(),
    Some("fn_name = \"compute\"")
);
```
