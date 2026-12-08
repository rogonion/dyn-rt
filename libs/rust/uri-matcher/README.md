# dyn-rt-uri-matcher

A **general-purpose URI pattern matching engine** over the RFC 3986 trees of
`dyn-rt-uri`. It knows nothing about kernels, markdown, or dyn-rt directives —
pattern-string → pattern tree → structural match against a parsed
`dyn_rt_uri::Uri` — so any module (a kernel router, a topic router, a CLI
matcher) can bind patterns to its own registries.

## Pattern grammar

```text
pattern = scheme ":" rest [ "?" query ] [ "#" fragment ]
scheme  = literal-scheme / "*"
rest    = "//" authority-chunk [ "/" path ]   (hierarchical)
        / opaque-chunk                          (no "//", e.g. mailto:*@gmail.com)
        / ""                                    (empty rest)
chunk   = literals with "*" (any substring; crosses "/" in opaque chunks)
          and "{a,b}" (XOR alternation of literals)
segment = chunk / "*" (exactly one segment) / "**" (zero or more segments)
```

- `?query` / `#frag` in a pattern match **exactly when present**, and are
  wildcards when absent.
- An exact `**` as the **authority** chunk additionally swallows the whole
  path: `dynrt://**` matches any hierarchical `dynrt:` URI, `dynrt://**/config`
  matches any `dynrt://…/config`.
- Matching is structural against the parsed `Uri` tree (not string regex over
  the whole URI): chunks compile to anchored regexes, path segments match
  recursively.

## Layers

- `src/domain.rs` — the pattern tree (`UriPattern`, `SchemePattern`,
  `ChunkPattern`/`ChunkPart`, `SegmentPattern`), chunk parsing (`{a,b}` alts
  first, then `*` stars, literal runs validated per component with the
  `dyn-rt-uri` grammar validators), chunk→regex compilation, and the canonical
  `to_pattern_string()` re-render.
- `src/application.rs` — `parse_pattern` (pattern string → tree),
  `matches(&UriPattern, &Uri)`, `matches_str(pattern, &Uri)`.
- `src/adapters/serde_json.rs` — JSON codec for pattern trees (feature
  `serde-json`).

## Example

```rust
use dyn_rt_uri::application::parse;
use dyn_rt_uri::domain::UriReference;
use dyn_rt_uri_matcher::application::{matches_str, parse_pattern};

let pattern = parse_pattern("dynrt://{md,fn}-kernel/{config,invoke}?op=run").unwrap();
let uri = match parse("dynrt://md-kernel/config?op=run").unwrap() {
    UriReference::Absolute(u) => u,
    _ => panic!("absolute"),
};
assert!(dyn_rt_uri_matcher::application::matches(&pattern, &uri));
assert!(!matches_str("mailto:*@gmail.com", &uri).unwrap());
```

## Tests

Data-driven from the shared conformance table
`libs/testdata/uri-matcher/patterns.json` (pattern + canonical render +
matches/rejects URI strings + typed error variant), so the TypeScript port
runs the same table: `tests/domain.rs` checks parse / error variant / canonical
render, `tests/application.rs` checks matching.
