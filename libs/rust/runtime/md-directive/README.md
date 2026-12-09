# dyn-rt-md-directive

The generic markdown-directive machinery (ADR 0018/0019): a **directive** is a
fenced code block in a code cell's markdown whose info string is
`<format> <absolute-URI>` (spaced) or `<format>?<absolute-URI>` (url-like).
The URI — parsed by `dyn-rt-uri` per RFC 3986 — is the request line, the format
token is the body's content type (required), and the fenced literal is the
optional body (`None` = pure-URI directive). REST analogy: request line ↔ the
absolute URI, `Content-Type` ↔ the format token, request body ↔ the literal.

Features:

- scheme-agnostic: any absolute URI tags a fence (`dynrt://…`, `https://…`, `mailto:…`) — this crate declares no scheme of its own
- `Directive` model + `parse_code_info` (info-string → `(format, Uri)`) + `DirectiveQuery` structured search (scheme / authority / authority-prefix / path / format / body-presence / query params)
- extraction into an Iterator-first `Directives` collection: a comrak `PostProcessor` (`DirectiveCollector`) gathers directives in document order, and every query returns the lazy `DirectiveIter` — plain `Iterator` HOFs (`filter`/`map`/`find`/`count`/…) are the primary API
- serde (de)serialization of bodies into typed shapes behind the `toml` / `json` / `yaml` features: `DirectiveExt::cast::<T>()`, `Directive::from_typed` / `pure`, `DirectiveCell` to compose a whole code cell
- re-exports `dyn_rt_uri`

Use cases:

- the shared vocabulary for every kernel's directives: md-uri-router-kernel's proxy stamps, rust-fn-kernel's `invoke` payloads, jsonpath-router-kernel's `lookup` payloads
- any markdown code cell that carries URI-addressed instructions alongside ordinary markdown
- constructing code cells programmatically (`DirectiveCell`) and reading them back (`extract`)

## Contents

- **domain**
  - [`src/domain.rs`](#srcdomainrs) — `Directive`, `parse_code_info`, `same_target`, `DirectiveQuery`
- **adapters**
  - [`src/adapters/directive_serde.rs`](#srcadaptersdirective_serders) — `DirectiveExt`, `from_typed`/`pure`, payload codecs, `DirectiveCell` (features `toml`/`json`/`yaml`)
- **application**
  - [`src/application.rs`](#srcapplicationrs) — `extract`, `with_parsed`, `DirectiveCollector`, `Directives`, `DirectiveIter`, `Directive::body_reflect`
- [`src/error.rs`](#srcerrorrs) — `MdDirectiveError` (variant brief + example)

## `src/domain.rs`

The directive model. A fence without a format token is plain code, not a
directive; only ABSOLUTE URIs tag a fence (relative refs and scheme-less
tokens are not tags).

### `Directive`

- represents: one directive — `uri: Uri` (the request line, always absolute), `format: String` (the code-block type / body content type, required), `body: Option<String>` (the trimmed fenced literal; `None` = pure-URI)
- methods: `has_body()`, `is(uri_str)` (same-target check against an absolute URI string — scheme+authority+path equal, query/body ignored), `to_fence()` (spaced render), `to_fence_url()` (url-like render)

### `parse_code_info`

- represents: parsing a fenced block's info string into `(format, absolute Uri)` — the first token's `?`-query (url-like form) or a later whitespace-separated token (spaced form) carries the URI
- returns: `None` when there is no format token or no absolute URI

### `same_target`

- represents: scheme + authority + path equality between two `Uri`s (query/fragment/body are data, not identity)

### `DirectiveQuery`

- represents: a structured, composable query predicate over directives — every condition set must hold (`matches`)
- builders: `scheme`, `authority` (full rendered authority), `authority_prefix` (dot-label host prefix), `path` (exact single-segment), `format`, `has_body`, `param(key, Option<value>)` (percent-decoded query param; `None` = presence only)

#### example(s)

```rust
use dyn_rt_md_directive::domain::{parse_code_info, Directive, DirectiveQuery, same_target};

// info string -> (format, absolute URI), spaced form
let (format, uri) = parse_code_info("toml dynrt://md-uri-router-kernel/invoke?op=run").unwrap();
assert_eq!(format, "toml");
assert_eq!(uri.to_uri_string(), "dynrt://md-uri-router-kernel/invoke?op=run");

// url-like form
let (format2, uri2) = parse_code_info("json?https://example.com/hook").unwrap();
assert_eq!(format2, "json");
assert_eq!(uri2.scheme, "https");

// no format token or no absolute URI -> not a directive
assert!(parse_code_info("rust fn main() {}").is_none());
assert!(parse_code_info("toml /relative/path").is_none());

let d = Directive {
    uri,
    format,
    body: Some("fn_name = \"add\"".to_string()),
};
assert!(d.has_body());
assert!(d.is("dynrt://md-uri-router-kernel/invoke")); // query ignored for identity
assert!(!d.is("dynrt://other/invoke"));

// same_target: scheme + authority + path equality
let (_, same) = parse_code_info("toml dynrt://md-uri-router-kernel/invoke?op=stop").unwrap();
assert!(same_target(&d.uri, &same));
assert!(!same_target(&d.uri, &parse_code_info("toml dynrt://other/invoke").unwrap().1));

// queries compose; matches() requires every condition
let q = DirectiveQuery::new()
    .scheme("dynrt")
    .authority("md-uri-router-kernel")
    .path("invoke")
    .format("toml")
    .param("op", Some("run"))
    .has_body(true);
assert!(q.matches(&d));
assert!(!DirectiveQuery::new().scheme("https").matches(&d));
```

## `src/adapters/directive_serde.rs`

Body (de)serialization via serde — the ONLY place the toml/json/yaml format
crates are imported (behind the `toml` / `json` / `yaml` features; `toml` is
default). Generic over the directive's target shape; each consumer defines its
own (e.g. a kernel's request struct).

### `DirectiveExt` (trait)

- represents: the serde-powered methods on `Directive`
- `cast::<T>()` — deserialize the body into `T` as the directive's format; errors `NoBody` on pure-URI directives

### `Directive::from_typed` / `Directive::pure`

- represent: the construction side — typed struct → directive with a body (`from_typed`), or a pure-URI directive (`pure`)

### `to_payload` / `from_payload` / `fence_of` / `fence_url_of` / `extract_first`

- represent: raw payload codecs for a declared format (`toml`/`json`/`yaml` only — anything else is `PayloadParse`/`PayloadSerialize`), single typed directive → fence markdown, and first-directive-targeting-uri → typed body

### `DirectiveCell`

- represents: a composer for a whole code-cell markdown — `add(uri, format, &instance)`, `add_raw(uri, format, body)` (empty body → pure-URI), `add_pure(uri, format)`, `to_markdown()` (fences joined by blank lines)
- the inverse round-trip is `Directives::from_code(cell.to_markdown())`

#### example(s)

```rust
use dyn_rt_md_directive::adapters::directive_serde::{
    DirectiveCell, DirectiveExt, extract_first, from_payload, to_payload,
};
use dyn_rt_md_directive::domain::Directive;
use dyn_rt_uri::application::parse as parse_uri;
use dyn_rt_uri::domain::UriReference;
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
struct KernelConfig {
    name: String,
    tags: Vec<String>,
}

fn abs(input: &str) -> dyn_rt_uri::domain::Uri {
    match parse_uri(input).unwrap() {
        UriReference::Absolute(u) => u,
        other => panic!("expected absolute URI, got {other:?}"),
    }
}

let cfg = KernelConfig {
    name: "rust-fn".to_string(),
    tags: vec!["fn".to_string(), "local".to_string()],
};

// typed -> payload text -> directive -> fence markdown
let payload = to_payload(&cfg, "toml").unwrap();
assert!(payload.contains("rust-fn"));
let d = Directive::from_typed(abs("dynrt://md-uri-router-kernel/config"), "toml", &cfg).unwrap();
assert!(d.has_body());
let fence = d.to_fence(); // spaced form: F + "toml dynrt://…" + body + F
assert!(fence.contains("dynrt://md-uri-router-kernel/config"));

// round-trip: fence markdown -> extract -> cast back to the typed shape
let set = dyn_rt_md_directive::extract(&fence).unwrap();
let back: KernelConfig = set
    .get("dynrt://md-uri-router-kernel/config")
    .unwrap()
    .cast()
    .unwrap();
assert_eq!(back, cfg);

// pure-URI directive: no body, cast fails with NoBody
let p = Directive::pure(abs("mailto:team@example.com"), "text");
assert!(!p.has_body());
assert!(p.cast::<KernelConfig>().is_err());

// DirectiveCell composes a whole code cell; extract() is the inverse
let cell = DirectiveCell::new()
    .add(abs("dynrt://md-uri-router-kernel/config"), "toml", &cfg)
    .unwrap()
    .add_pure(abs("mailto:team@example.com"), "text")
    .to_markdown();
assert!(cell.contains("mailto:team@example.com"));
let set2 = dyn_rt_md_directive::extract(&cell).unwrap();
assert_eq!(set2.len(), 2);
let first: Option<KernelConfig> =
    extract_first(&set2, "dynrt://md-uri-router-kernel/config").unwrap();
assert_eq!(first, Some(cfg.clone()));

// raw payload codec round-trip
let raw = from_payload::<KernelConfig>("toml", &payload).unwrap();
assert_eq!(raw, cfg);
```

## `src/application.rs`

Extraction and the Iterator-first collection: a comrak `PostProcessor` collects
a code cell's directives in document order into a `Directives` set, whose
entire query surface returns the lazy `DirectiveIter`.

### `DirectiveCollector`

- represents: the comrak `PostProcessor` that gathers `Directive`s from code-block info strings in document order (`pub directives: Vec<Directive>`)

### `extract` / `with_parsed`

- represent: parse a code cell's markdown and extract its `Directives` (`extract`, AST dropped) — or run a closure with the AST root AND the directives while the arena is alive (`with_parsed(parser, code, f)`)

### `Directives`

- represents: the directives of one code cell — `from_code`, `from_directives`, `as_slice`, `len`, `is_empty`, `iter`
- query surface (all return `DirectiveIter`): `search(&DirectiveQuery)`, `get(uri_str)`, `by_scheme`, `by_authority`, `by_authority_prefix`, `by_path`, `by_query(key, value)`, `by_format`, `with_body(bool)`
- `&Directives` is `IntoIterator`

### `DirectiveIter<'a>`

- represents: a lazy filtered iterator over the set — a plain `Iterator<Item = &Directive>`, so `filter`/`map`/`reduce`/`find`/`count`/`next`/`collect`/… apply directly

### `Directive::body_reflect`

- represents: the body parsed as a reflect tree via the declared format (features `toml`/`yaml`/`json`); `Ok(None)` for pure-URI directives

#### example(s)

```rust
use dyn_rt_md_directive::application::extract;
use dyn_rt_md_directive::domain::DirectiveQuery;

const F: &str = "\u{60}\u{60}\u{60}"; // three backticks, escaped so this doc's fences stay intact
let cell = format!(
    "# notes\n\n{F}toml dynrt://md-uri-router-kernel/invoke?op=run\nfn_name = \"add\"\n{F}\n\nplain code is not a directive:\n\n{F}rust\nlet x = 1;\n{F}\n\n{F}text mailto:team@example.com\n{F}\n"
);

let set = extract(&cell).unwrap();
assert_eq!(set.len(), 2); // the rust fence has no URI tag

let invoke = set.get("dynrt://md-uri-router-kernel/invoke").unwrap();
assert_eq!(invoke.format, "toml");
assert_eq!(invoke.body.as_deref(), Some("fn_name = \"add\""));

// Iterator HOFs are the primary API
assert_eq!(set.iter().filter(|d| d.has_body()).count(), 1);
let pure = set.by_scheme("mailto").next().unwrap();
assert!(!pure.has_body());
assert_eq!(pure.uri.to_uri_string(), "mailto:team@example.com");

// structured queries: every condition must hold
let q = DirectiveQuery::new().scheme("dynrt").param("op", Some("run"));
assert_eq!(set.search(&q).count(), 1);
assert_eq!(set.by_query("op", Some("run")).count(), 1);
assert_eq!(set.with_body(true).count(), 1);
assert_eq!(set.with_body(false).count(), 1);

// body as a reflect tree via the declared format (toml feature)
let tree = invoke.body_reflect().unwrap();
assert!(tree.is_some());
```

## `src/error.rs`

One closed error enum for the module (ADR 0002).

### `MdDirectiveError`

- `Markdown { message }` — the code-cell markdown failed to parse (`From<MarkdownError>`)
- `NoBody { uri }` — a payload operation on a pure-URI directive (e.g. `cast::<T>()` with no body)
- `PayloadParse { format, message }` — the body did not parse as its declared format, or the format is not `toml`/`json`/`yaml`
- `PayloadSerialize { format, message }` — the typed shape could not be serialized as the declared format
- `Adapter(Box<dyn std::error::Error>)` — an underlying adapter failed; chained via `Error::source()`

#### example(s)

```rust
use dyn_rt_md_directive::adapters::directive_serde::{from_payload, to_payload, DirectiveExt};
use dyn_rt_md_directive::domain::Directive;
use dyn_rt_md_directive::error::MdDirectiveError;
use dyn_rt_uri::application::parse as parse_uri;
use dyn_rt_uri::domain::UriReference;
use serde::Deserialize;

#[derive(serde::Serialize, Deserialize, Debug)]
struct Cfg {
    name: String,
}

let uri = match parse_uri("dynrt://md-uri-router-kernel/config").unwrap() {
    UriReference::Absolute(u) => u,
    _ => panic!(),
};

// cast on a pure-URI directive -> NoBody
let pure = Directive::pure(uri, "toml");
let err = pure.cast::<Cfg>().unwrap_err();
assert!(matches!(err, MdDirectiveError::NoBody { .. }));

// invalid body text -> PayloadParse
let err = from_payload::<Cfg>("toml", "not valid = [").unwrap_err();
assert!(matches!(err, MdDirectiveError::PayloadParse { .. }));

// unknown format -> PayloadSerialize / PayloadParse
let cfg = Cfg { name: "x".to_string() };
let err = to_payload(&cfg, "xml").unwrap_err();
assert!(matches!(
    err,
    MdDirectiveError::PayloadSerialize { ref format, .. } if format == "xml"
));
```
