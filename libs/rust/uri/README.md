# dyn-rt-uri

A general-purpose **RFC 3986 (STD 66)** URI parser: parse a string into a tree
(`UriReference`) with 100% ABNF validation, and render the tree back canonically
(section 5.3 recomposition).

Features:

- absolute URIs and relative references: scheme, authority (userinfo /
  IP-literal incl. IPv6 + RFC 6874 zone + IPvFuture / IPv4 dec-octets / reg-name,
  port), all path forms (abempty / absolute / rootless / noscheme / empty),
  query, fragment, pct-encoded (`%HH`) checks
- a validating builder (`Uri::builder()`) for construction instead of
  string-assembly
- helpers: `percent_decode`, `percent_decode_str`, `query_pairs`
- JSON codec for the tree behind feature `serde-json` (adapter-only serde_json)
- only `regex` is used (allowed in domain/application by ADR 0002); splitting
  uses named single-purpose regexes in an explicit ordered sequence (ADR 0005)

Use cases:

- the request-line syntax for dyn-rt markdown directives (`dyn-rt-md-directive`)
  and uri-matcher patterns (`dyn-rt-uri-matcher`)
- addressing kernels/providers in the jupyter runtime (`dynrt://…`)

Out of scope: section 5 reference _resolution_ (merging a relative reference
against a base) — directive tags and lookups are absolute URIs.

## Contents

- **domain**
  - [`src/domain/grammar.rs`](#srcdomaingrammarrs) — named regexes + validators + splitters
  - [`src/domain/ip.rs`](#srcdomainiprs) — `IpLiteral`, `Ipv4Address`, `Ipv6Address`
  - [`src/domain/authority.rs`](#srcdomainauthorityrs) — `Authority`, `Host`
  - [`src/domain/path.rs`](#srcdomainpathrs) — `Path`
  - [`src/domain/reference.rs`](#srcdomainreferencers) — `UriReference`, `Uri`, `RelativeRef` + renderers
  - [`src/domain/builder.rs`](#srcdomainbuilderrs) — `Uri::builder()`
- **application**
  - [`src/application.rs`](#srcapplicationrs) — `parse`, `render`, `percent_decode(_str)`, `query_pairs`
- **adapters**
  - [`src/adapters/serde_json.rs`](#srcadaptlersserde_jsonrs) — JSON codec (feature `serde-json`)
- [`src/error.rs`](#srcerrorrs) — `UriError`

## `src/domain/grammar.rs`

The named single-purpose regexes (ADR 0005), the per-component validators
(`is_valid_scheme`, `is_valid_reg_name`, `is_valid_userinfo`, `is_valid_port`,
`is_valid_segment`, `is_valid_query_or_fragment`, pct checks, …) and the
splitter accessors the parser applies in an explicit ordered sequence.
Declaration-only for users — exercised through `application::parse`.

## `src/domain/ip.rs`

### `IpLiteral`, `Ipv4Address`, `Ipv6Address`

What they represent: IP-literal hosts — IPv4 (dec-octets), IPv6 (8 hextets +
optional RFC 6874 `%zone`, canonical compressed render), IPvFuture. Purpose:
validating and rendering IP hosts inside authorities.

#### example(s)

```rust
use dyn_rt_uri::application::parse;
use dyn_rt_uri::domain::{Host, UriReference};

let r = parse("http://[2001:db8::1]:8080/x").unwrap();
let UriReference::Absolute(u) = r else { panic!("absolute") };
let authority = u.authority.as_ref().unwrap();
let Host::IpLiteral(dyn_rt_uri::domain::IpLiteral::Ipv6(v6)) = &authority.host else {
    panic!("ipv6")
};
assert_eq!(v6.to_uri_string(), "2001:db8::1"); // brackets are added by the authority renderer
assert_eq!(authority.port.as_deref(), Some("8080"));
```

## `src/domain/authority.rs`

### `Authority`, `Host`

What they represent: `authority = [userinfo "@"] host [":" port]` with
`Host = RegName / IPv4 / IpLiteral`. Purpose: the authority component of a
hierarchical URI.

#### example(s)

```rust
use dyn_rt_uri::application::parse;
use dyn_rt_uri::domain::{Host, UriReference};

let r = parse("dynrt://user@md-uri-router-kernel:8080/config?op=run#frag").unwrap();
let UriReference::Absolute(u) = &r else { panic!("absolute") };
let a = u.authority.as_ref().unwrap();
assert_eq!(a.userinfo.as_deref(), Some("user"));
assert_eq!(a.host, Host::RegName("md-uri-router-kernel".to_string()));
assert_eq!(a.port.as_deref(), Some("8080"));
assert_eq!(u.query.as_deref(), Some("op=run"));
assert_eq!(u.fragment.as_deref(), Some("frag"));
```

## `src/domain/path.rs`

### `Path`

What it represents: the path in one of its grammar forms — `Abempty` /
`Absolute` / `Rootless` / `Noscheme` / `Empty` (segments keep their raw text,
pct-encoded intact). Purpose: uniform path handling across URI forms.

#### example(s)

```rust
use dyn_rt_uri::application::parse;
use dyn_rt_uri::domain::{Path, UriReference};

let UriReference::Absolute(u) = parse("mailto:alice@example.com").unwrap() else { panic!() };
assert_eq!(u.path, Path::Rootless(vec!["alice@example.com".to_string()])); // the mailto-style case
let UriReference::Absolute(u2) = parse("dynrt://h/a/b").unwrap() else { panic!() };
assert_eq!(u2.path, Path::Abempty(vec!["a".into(), "b".into()]));
```

## `src/domain/reference.rs`

### `UriReference`, `Uri`, `RelativeRef` + `to_uri_string()`

What they represent: the top of the tree — `UriReference::Absolute(Uri)` /
`Relative(RelativeRef)`; `Uri { scheme, authority, path, query, fragment }`.
`to_uri_string()` renders per section 5.3 (component recomposition).
Purpose: the parsed URI every consumer works with.

#### example(s)

```rust
use dyn_rt_uri::application::{parse, render};
use dyn_rt_uri::domain::UriReference;

let r = parse("dynrt://h/config?op=run").unwrap();
assert_eq!(render(&r), "dynrt://h/config?op=run"); // round-trip stable
let rel = parse("a/b?query#f").unwrap();
assert!(matches!(rel, UriReference::Relative(_)));
assert_eq!(render(&rel), "a/b?query#f");
```

## `src/domain/builder.rs`

### `Uri::builder()`

What it is: the validating construction side — each setter validates with the
grammar validators; `build()` composes the tree. Purpose: construct URIs without
hand-assembling strings (used by md-uri-router-kernel for stamp URIs).

#### example(s)

```rust
use dyn_rt_uri::domain::Uri;

let uri = Uri::builder()
    .scheme("dynrt")
    .authority_host("md-uri-router-kernel")
    .path_segments(&["proxied-by"])
    .query_param("chain", "inst-1,inst-2")
    .query_param("target", "dynrt://echo/run")
    .fragment("sec")
    .build()
    .unwrap();
assert_eq!(
    uri.to_uri_string(),
    "dynrt://md-uri-router-kernel/proxied-by?chain=inst-1,inst-2&target=dynrt://echo/run#sec"
);
// invalid parts are rejected at the setter/build:
assert!(Uri::builder().scheme("1bad").build().is_err());
```

## `src/application.rs`

The primary functions.

### `parse` / `render`

What: `parse(&str) -> Result<UriReference, UriError>` with 100% ABNF validation;
`render(&UriReference) -> String` canonical re-render.

#### example(s)

```rust
use dyn_rt_uri::application::{parse, render};

let tree = parse("ftp://ftp.is.co.za/rfc/rfc1808.txt").unwrap();
assert_eq!(render(&tree), "ftp://ftp.is.co.za/rfc/rfc1808.txt");
assert!(parse("not a uri %zz").is_err()); // invalid pct / spaces rejected
```

### `percent_decode` / `percent_decode_str`

What: pct-decode a string to bytes / to a UTF-8 `String`; `%HH` validated.

#### example(s)

```rust
use dyn_rt_uri::application::{percent_decode, percent_decode_str};

assert_eq!(percent_decode_str("%2f%2F").unwrap(), "//");
assert_eq!(percent_decode("a%20b%41").unwrap(), b"a bA".to_vec());
assert!(percent_decode("a%2").is_err());
```

### `query_pairs`

What: `query_pairs(&Uri) -> Result<Option<Vec<(String, String)>>>` — `&`
split, first `=` split, pct-decoded, flag params get an empty value.

#### example(s)

```rust
use dyn_rt_uri::application::{parse, query_pairs};
use dyn_rt_uri::domain::UriReference;

let UriReference::Absolute(u) = parse("dynrt://h/p?op=run&empty=&flag&x=%41").unwrap() else { panic!() };
let pairs = query_pairs(&u).unwrap().unwrap();
assert_eq!(
    pairs,
    vec![
        ("op".to_string(), "run".to_string()),
        ("empty".to_string(), String::new()),
        ("flag".to_string(), String::new()),
        ("x".to_string(), "A".to_string()),
    ]
);
```

## `src/adapters/serde_json.rs` (feature `serde-json`)

### `to_json` / `from_json`

What: JSON codec for the tree — serde_json imported only here (ADR 0002/0003).

#### example(s)

```rust
use dyn_rt_uri::adapters::serde_json::{from_json, to_json};
use dyn_rt_uri::application::parse;

let tree = parse("dynrt://h/a?b=c").unwrap();
let json = to_json(&tree).unwrap();
let back = from_json(&json).unwrap();
assert_eq!(back, tree);
```

## `src/error.rs`

`UriError` — the module's closed `#[non_exhaustive]` error enum. Variants, with
when each occurs:

- `InvalidScheme` / `InvalidFragment` / `InvalidQuery` / `InvalidAuthority` /
  `InvalidUserinfo` / `InvalidHost` / `InvalidPort` / `InvalidPath` — the
  component failed ABNF validation
- `InvalidIpv4Address` / `InvalidIpLiteral` / `InvalidIpv6Address` /
  `InvalidIpFuture` — the IP-literal forms failed their specific grammars
- `InvalidPctEncoded { component, value }` — a `%` not followed by two HEXDIG
- `Adapter(…)` — the serde_json codec failed

#### example(s)

```rust
use dyn_rt_uri::application::parse;
use dyn_rt_uri::UriError;

let err = parse("dynrt://h/a%zz").unwrap_err(); // % not followed by two HEXDIG
assert!(matches!(
    err,
    UriError::InvalidPctEncoded {
        component: "path",
        ..
    }
));
```

---

Part of [dyn-rt](https://github.com/rogonion/dyn-rt). License: MIT (see LICENSE).
