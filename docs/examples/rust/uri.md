# Examples — `uri` (Rust)

Module crate: `dyn-rt-uri` (`libs/rust/uri`). A general-purpose **RFC 3986
(STD 66)** URI parser: `parse` a string into a tree (`UriReference`) with 100%
ABNF validation, and render the tree back canonically (`to_uri_string`,
section 5.3 recomposition). Covers absolute URIs and relative references,
authorities (userinfo / IP-literal incl. IPv6 + zone / IPv4 / reg-name, port),
all path forms, query, fragment, and pct-encoded validation. Only `regex` is
used (ADR 0002 allows it in domain/application); splitting uses named
single-purpose regexes in an explicit ordered sequence (ADR 0005).

Every snippet below was executed against the current code.

## Parse an absolute URI into the tree

```rust
use dyn_rt_uri::application::parse;
use dyn_rt_uri::domain::{Host, Path, UriReference};

let reference = parse("dynrt://user@md-router-kernel:8080/config?op=run#frag").unwrap();
let UriReference::Absolute(uri) = &reference else { panic!("absolute") };

assert_eq!(uri.scheme, "dynrt");
let authority = uri.authority.as_ref().unwrap();
assert_eq!(authority.userinfo.as_deref(), Some("user"));
assert_eq!(authority.host, Host::RegName("md-router-kernel".to_string()));
assert_eq!(authority.port.as_deref(), Some("8080"));
assert_eq!(uri.path, Path::Abempty(vec!["config".to_string()]));
assert_eq!(uri.query.as_deref(), Some("op=run"));
assert_eq!(uri.fragment.as_deref(), Some("frag"));
```

## Render the tree back (canonical form), round-trip stable

```rust
use dyn_rt_uri::application::{parse, render};

let input = "dynrt://md-router-kernel/config?op=run";
let tree = parse(input).unwrap();
assert_eq!(render(&tree), input); // already canonical

// IPv6 renders in canonical compressed form (RFC 4291 section 2.2)
let tree = parse("dynrt://[0:0:0:0:0:ffff:c0a8:1]/x").unwrap();
assert_eq!(render(&tree), "dynrt://[::ffff:c0a8:1]/x");

// parse -> render -> parse is a fixed point
let once = parse("https://example.com/docs/page?lang=en#section").unwrap();
let rendered = render(&once);
assert_eq!(render(&parse(&rendered).unwrap()), rendered);
```

## Opaque URIs and relative references

```rust
use dyn_rt_uri::application::{parse, render};
use dyn_rt_uri::domain::{Path, UriReference};

// mailto: has no "//" authority — the address is a path-rootless
let UriReference::Absolute(mail) = parse("mailto:ada@example.com").unwrap() else { panic!() };
assert_eq!(mail.authority, None);
assert_eq!(mail.path, Path::Rootless(vec!["ada@example.com".to_string()]));

// relative references parse too (section 4.1)
assert_eq!(render(&parse("//example.com/p?q#f").unwrap()), "//example.com/p?q#f");
assert_eq!(render(&parse("../g").unwrap()), "../g");
assert_eq!(render(&parse("#f").unwrap()), "#f");
```

## Validation errors are typed, per component

```rust
use dyn_rt_uri::application::parse;

assert!(parse("dynrt://host:8a/x").is_err());        // port not *DIGIT
assert!(parse("dynrt://host/a%2").is_err());          // truncated pct-encoded
assert!(parse("dynrt://exa mple.com/").is_err());     // space in reg-name
assert!(parse("dynrt://[1:2:3:4:5:6:7:8:9]/x").is_err()); // too many IPv6 groups
assert!(parse("dynrt://[v1.]/x").is_err());           // malformed IPvFuture
```

## Construct a URI with the validating builder

```rust
use dyn_rt_uri::application::parse;
use dyn_rt_uri::domain::{Uri, UriReference};

// setters validate with the grammar; build() composes; render->parse round-trips
let uri = Uri::builder()
    .scheme("dynrt")
    .authority_host("md-router-kernel")
    .path_segments(&["config"])
    .query_param("op", "run")
    .build()
    .unwrap();
assert_eq!(uri.to_uri_string(), "dynrt://md-router-kernel/config?op=run");

// query values are pct-encoded where the charset disallows the char
let uri = Uri::builder()
    .scheme("dynrt")
    .authority_host("h")
    .query_param("q", "a b&c=d")
    .build()
    .unwrap();
assert_eq!(uri.to_uri_string(), "dynrt://h?q=a%20b%26c%3Dd");

// invalid parts are typed errors, never a panic
assert!(Uri::builder().scheme("1bad").build().is_err());
assert!(Uri::builder().authority_host("h").build().is_err()); // no scheme

// the built tree reparses to itself
let UriReference::Absolute(again) = parse(&uri.to_uri_string()).unwrap() else { panic!() };
assert_eq!(again, uri);
```

## Query pairs and percent-decoding

```rust
use dyn_rt_uri::application::{parse, percent_decode_str, query_pairs};
use dyn_rt_uri::domain::UriReference;

let UriReference::Absolute(uri) = parse("dynrt://h/p?op=run&x=%41&flag").unwrap() else { panic!() };
let pairs = query_pairs(&uri).unwrap().unwrap();
assert_eq!(
    pairs,
    vec![
        ("op".to_string(), "run".to_string()),
        ("x".to_string(), "A".to_string()),
        ("flag".to_string(), "".to_string()),
    ]
);
assert_eq!(percent_decode_str("a%20b").unwrap(), "a b");
```
