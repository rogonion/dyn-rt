# Examples — `uri-matcher` (Rust)

Module crate: `dyn-rt-uri-matcher` (`libs/rust/uri-matcher`). A general-purpose
**URI pattern matching engine** over `dyn-rt-uri` trees — zenoh-style key
expressions over RFC 3986 URIs, extended with `{a,b}` XOR alternation. It is
deliberately **not kernel-tied**: any module can declare patterns and match
parsed URIs against them. Matching is structural (pattern tree vs `Uri` tree),
never a regex over the raw URI string.

Pattern grammar: `scheme://authority-chunk/seg/seg…?query#frag` (hierarchical)
or `scheme:opaque-chunk?query#frag` (opaque, e.g. `mailto:*@gmail.com`).
`*` inside a chunk = any substring (crosses `/` in opaque chunks); `*` as a
whole path segment = exactly one segment; `**` = zero or more segments (an
exact `**` authority also swallows the path, so `dynrt://**` is "any
hierarchical dynrt URI"); `{a,b}` = XOR. `?query`/`#frag` match exactly when
present in the pattern, wildcard when absent.

Every snippet below was executed against the current code.

## Parse a pattern and render it back canonically

```rust
use dyn_rt_uri_matcher::application::parse_pattern;

let pattern = parse_pattern("dynrt://{md,fn}-kernel/{config, invoke}?op=run").unwrap();
// whitespace inside {a,b} is normalized in the canonical render
assert_eq!(pattern.to_pattern_string(), "dynrt://{md,fn}-kernel/{config,invoke}?op=run");
```

## Match parsed URIs structurally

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
// absent ?query/#fragment in the pattern are wildcards
assert!(matches(&config, &uri("dynrt://md-uri-router-kernel/config?op=run#x")));
assert!(!matches(&config, &uri("dynrt://md-uri-router-kernel/invoke")));

// one-shot convenience
assert!(matches_str("dynrt://h/{config,invoke}", &uri("dynrt://h/invoke")).unwrap());
assert!(!matches_str("dynrt://h/{config,invoke}", &uri("dynrt://h/delete")).unwrap());
```

## Wildcards: `*`, `**`, XOR, and opaque schemes

```rust
use dyn_rt_uri::application::parse;
use dyn_rt_uri::domain::UriReference;
use dyn_rt_uri_matcher::application::matches_str;

fn m(pattern: &str, input: &str) -> bool {
    let uri = match parse(input).unwrap() {
        UriReference::Absolute(u) => u,
        _ => panic!("absolute"),
    };
    matches_str(pattern, &uri).unwrap()
}

// * as a full segment = exactly one segment
assert!(m("dynrt://h/*", "dynrt://h/config"));
assert!(!m("dynrt://h/*", "dynrt://h"));        // zero segments: no
assert!(!m("dynrt://h/*", "dynrt://h/a/b"));    // two segments: no
// ** = zero or more segments; exact ** authority swallows the path too
assert!(m("dynrt://h/**", "dynrt://h"));
assert!(m("dynrt://h/**", "dynrt://h/a/b/c"));
assert!(m("dynrt://**", "dynrt://any.host/a/b"));
assert!(m("dynrt://**/config", "dynrt://h/a/config"));
// * inside a chunk is a substring wildcard; opaque * crosses /
assert!(m("dynrt://*-kernel/config", "dynrt://rust-fn-kernel/config"));
assert!(m("urn:example:*", "urn:example:a/b/c"));
// mailto-style opaque patterns
assert!(m("mailto:*@gmail.com", "mailto:alice@gmail.com"));
assert!(!m("mailto:*@gmail.com", "mailto:alice@yahoo.com"));
// ?query matches exactly when present in the pattern
assert!(m("dynrt://h/c?op=run", "dynrt://h/c?op=run"));
assert!(!m("dynrt://h/c?op=run", "dynrt://h/c?op=stop"));
assert!(!m("dynrt://h/c?op=run", "dynrt://h/c"));
```

## Invalid patterns are typed errors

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

## Conformance table

The full pattern/match matrix (29 cases: literals, wildcards, XOR, opaque
schemes, exact query/fragment, and every error variant) lives in the shared
table `libs/testdata/uri-matcher/patterns.json`, executed by
`tests/domain.rs` (parse + canonical render) and `tests/application.rs`
(matching) — the TypeScript port runs the same table.
