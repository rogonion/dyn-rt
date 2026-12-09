# dyn-rt-uri-matcher

A general-purpose **URI pattern matching engine** over the RFC 3986 trees of
`dyn-rt-uri` — zenoh-style key expressions extended with `{a,b}` XOR
alternation. It knows nothing about kernels, markdown, or dyn-rt: it is a pure
pattern-string → pattern-tree → match engine, so any module can bind patterns
to its own registries.

Features:

- pattern grammar: `scheme://authority-chunk/seg/seg…?query#frag`
  (hierarchical) or `scheme:opaque-chunk` (e.g. `mailto:*@gmail.com`)
- `*` inside a chunk = any substring (crosses `/` in opaque chunks); `*` as a
  whole path segment = exactly one segment; `**` = zero or more segments (an
  exact `**` authority also swallows the path, so `dynrt://**` = any
  hierarchical `dynrt:` URI); `{a,b}` = XOR alternation
- `?query` / `#frag` in a pattern match **exactly when present**, wildcard when
  absent — a pattern with only scheme+authority+path accepts ANY query/fragment
- matching is structural against the parsed `Uri` tree (chunks compile to
  anchored regexes; segments match recursively), never a regex over the raw URI
  string
- canonical `to_pattern_string()` re-render; JSON codec behind `serde-json`

Use cases:

- kernelspec declarations in the jupyter runtime: a kernel registers
  `uri_patterns` (matched here) + `formats`, and the md-uri-router-kernel
  routes a cell's first un-stamped directive by them
- any topic/address router over URIs (zenoh-style)

## Contents

- **domain**
  - [`src/domain.rs`](#srcdomainrs) — the pattern tree + chunk parsing/compilation
- **application**
  - [`src/application.rs`](#srcapplicationrs) — `parse_pattern`, `matches`, `matches_str`
- **adapters**
  - [`src/adapters/serde_json.rs`](#srcadaptlersserde_jsonrs) — JSON codec (feature `serde-json`)
- [`src/error.rs`](#srcerrorrs) — `UriPatternError`

## `src/domain.rs`

The pattern tree and grammar (ADR 0005: named regexes, explicit ordered steps).

### `UriPattern`, `SchemePattern`, `ChunkPattern`/`ChunkPart`, `SegmentPattern`

What they represent: the parsed pattern — scheme (`Lit`/`Any`), an authority
chunk + path segments (hierarchical) or one opaque chunk, plus optional exact
`query`/`fragment`. `ChunkPart` is `Lit` / `Star` / `Alt(Vec<String>)`;
`SegmentPattern` is `Chunk` / `AnyOne` (`*`) / `AnyRest` (`**`).
`to_pattern_string()` re-renders canonically.

#### example(s)

```rust
use dyn_rt_uri_matcher::application::parse_pattern;

let p = parse_pattern("dynrt://{md,fn}-kernel/{config, invoke}?op=run").unwrap();
// whitespace inside {a,b} normalizes in the canonical render
assert_eq!(
    p.to_pattern_string(),
    "dynrt://{md,fn}-kernel/{config,invoke}?op=run"
);
```

## `src/application.rs`

The primary functions.

### `parse_pattern`

What: `parse_pattern(&str) -> Result<UriPattern, UriPatternError>` — pattern
string → validated tree (literal runs validated per component with the
`dyn-rt-uri` grammar validators).

### `matches` / `matches_str`

What: structural match of a parsed `Uri` against a pattern
(`matches(&UriPattern, &Uri)`), or parse+match in one call
(`matches_str(pattern, &Uri)`).

#### example(s)

```rust
use dyn_rt_uri::application::parse;
use dyn_rt_uri::domain::UriReference;
use dyn_rt_uri_matcher::application::{matches, matches_str, parse_pattern};

fn uri(input: &str) -> dyn_rt_uri::Uri {
    match parse(input).unwrap() {
        UriReference::Absolute(u) => u,
        _ => panic!("absolute"),
    }
}

let config = parse_pattern("dynrt://md-uri-router-kernel/config").unwrap();
assert!(matches(&config, &uri("dynrt://md-uri-router-kernel/config")));
// absent ?query/#fragment in the pattern are wildcards:
assert!(matches(&config, &uri("dynrt://md-uri-router-kernel/config?op=run#x")));
assert!(!matches(&config, &uri("dynrt://md-uri-router-kernel/invoke")));

// wildcards, XOR, opaque schemes:
assert!(matches_str("dynrt://h/*", &uri("dynrt://h/config")).unwrap());
assert!(!matches_str("dynrt://h/*", &uri("dynrt://h")).unwrap()); // * = exactly one segment
assert!(matches_str("dynrt://h/**", &uri("dynrt://h/a/b")).unwrap()); // ** = zero or more
assert!(matches_str("dynrt://**", &uri("dynrt://any.host/a/b")).unwrap()); // ** authority swallows path
assert!(matches_str("dynrt://h/{config,invoke}", &uri("dynrt://h/invoke")).unwrap());
assert!(matches_str("mailto:*@gmail.com", &uri("mailto:alice@gmail.com")).unwrap());
assert!(!matches_str("mailto:*@gmail.com", &uri("mailto:alice@yahoo.com")).unwrap());
// ?query in the pattern matches exactly when present:
assert!(matches_str("dynrt://h/c?op=run", &uri("dynrt://h/c?op=run")).unwrap());
assert!(!matches_str("dynrt://h/c?op=run", &uri("dynrt://h/c?op=stop")).unwrap());
```

## `src/adapters/serde_json.rs` (feature `serde-json`)

### `to_json` / `from_json`

What: JSON codec for pattern trees — serde_json imported only here
(ADR 0002/0003).

#### example(s)

```rust
use dyn_rt_uri_matcher::adapters::serde_json::{from_json, to_json};
use dyn_rt_uri_matcher::application::parse_pattern;

let p = parse_pattern("dynrt://h/{a,b}").unwrap();
let json = to_json(&p).unwrap();
assert_eq!(from_json(&json).unwrap(), p);
```

## `src/error.rs`

`UriPatternError` — the module's closed `#[non_exhaustive]` error enum. Variants,
with when each occurs:

- `InvalidScheme { value }` — the scheme part is neither a valid scheme nor `*`
- `InvalidChunk { component, value }` — a chunk's literal run failed the
  component's charset, or an empty `{}` alternation
- `InvalidSegment { value }` — a segment pattern is malformed (e.g. `**`
  embedded in a segment)
- `InvalidQueryOrFragment { value }` — the pattern's `?query`/`#fragment` is
  invalid
- `Adapter(…)` — the serde_json codec failed

#### example(s)

```rust
use dyn_rt_uri_matcher::UriPatternError;
use dyn_rt_uri_matcher::application::parse_pattern;

assert!(matches!(
    parse_pattern("1bad://x"),
    Err(UriPatternError::InvalidScheme { .. })
));
assert!(matches!(
    parse_pattern("dynrt://h/a**b"),
    Err(UriPatternError::InvalidSegment { .. })
));
assert!(matches!(
    parse_pattern("dynrt://h/{}"),
    Err(UriPatternError::InvalidChunk { .. })
));
```

---

Conformance: the full pattern/match matrix lives in the shared table
`libs/testdata/uri-matcher/patterns.json` (29 cases), run by this crate's
`tests/` and reusable by the TypeScript port.

Part of [dyn-rt](https://github.com/rogonion/dyn-rt). License: MIT (see LICENSE).
