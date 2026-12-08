# dyn-rt-md-directive

The generic **markdown-directive machinery** (ADR 0018/0019, rewritten). A code
cell is markdown; a fenced block whose info string is `<format> <absolute-URI>`
(spaced) or `<format>?<absolute-URI>` (url-like) is a **directive**:

- the **URI** — parsed by `dyn-rt-uri` (RFC 3986) — is the directive's _request
  line_: scheme + authority + path address the target, `?query` carries params.
  Any scheme works (`dynrt://…`, `https://…`, `mailto:…`); this crate declares
  **no scheme of its own**. Only absolute URIs tag a fence.
- the **format token** (code-block type) is the body's content type and is
  REQUIRED — a fence without it is plain code, not a directive. It doubles as a
  query dimension (`by_format`).
- the fenced **literal is the optional body**: present → payload directive,
  empty → **pure-URI directive** (`body: None`).

REST analogy: request line `METHOD /resource?query` ↔ the absolute URI (the
operation lives in path/query, e.g. `…/invoke`, `?op=run`); `Content-Type` ↔
the format token; request body ↔ the fenced literal.

## Layers

- `src/domain.rs` — `Directive { uri, format, body }` (`has_body`, `is`,
  `to_fence` / `to_fence_url`), `parse_code_info` (format token + absolute-URI
  tag), `DirectiveQuery` (`scheme` / `authority` / `authority_prefix` / `path` /
  `param` / `format` / `has_body`, ANDed in `matches`).
- `src/application.rs` — comrak `PostProcessor` extraction and the
  **Iterator-first** `Directives` collection: `iter()`, `search(&query)`,
  `by_scheme` / `by_authority` / `by_authority_prefix` / `by_path` / `by_query` /
  `by_format` / `with_body`, `get(uri)` — all returning the lazy
  `DirectiveIter` (an `Iterator`, so `filter`/`map`/`reduce`/`find`/`count`/
  `next`/`collect` are the primary API). `Directive::body_reflect()` parses the
  body as its declared format via reflect's deser helpers (features
  `toml`/`yaml`/`json`).
- `src/adapters/directive_serde.rs` — serde (de)serialization of bodies into
  typed shapes (format crates imported only here, behind features, ADR
  0002/0003): `DirectiveExt::cast::<T>()` (errors `NoBody` on pure-URI
  directives), `Directive::from_typed` / `Directive::pure`, `to_payload` /
  `from_payload`, `fence_of` / `fence_url_of`, `extract_first`, and the
  `DirectiveCell` builder (`add` / `add_raw` / `add_pure` / `to_markdown`).
  Each consumer defines its OWN directive shape; this crate only provides the
  machinery. Directive URIs are constructed with `dyn_rt_uri::Uri::builder()`
  (re-exported as `dyn_rt_md_directive::dyn_rt_uri`), not by hand-assembling
  the tree.

## Example

````rust
use dyn_rt_md_directive::application::{extract, Directives};
use dyn_rt_md_directive::domain::DirectiveQuery;
use dyn_rt_uri::application::parse as parse_uri;

let cell = "```toml dynrt://md-router-kernel/config?op=run\nname = \"rust-fn\"\n```\n\n```text mailto:ada@example.com\n```\n";
let set = Directives::from_code(cell)?;
assert_eq!(set.len(), 2);

// Iterator-first queries: every method returns a lazy DirectiveIter
let pure: Vec<_> = set.with_body(false).collect();
assert_eq!(pure[0].uri.to_uri_string(), "mailto:ada@example.com");
let hits: Vec<_> = set
    .search(&DirectiveQuery::new().scheme("dynrt").param("op", Some("run")))
    .collect();
assert_eq!(hits.len(), 1);
assert_eq!(set.get("dynrt://md-router-kernel/config").unwrap().has_body(), true);
````

## Features

- `toml` (default), `json`, `yaml` — body payload formats for the serde
  adapter and `body_reflect()`. The format token itself is free-form.
