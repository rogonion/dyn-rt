# dyn-rt-uri

A general-purpose **RFC 3986 (STD 66) URI parser**: parse an absolute URI or a
relative reference into a tree and render it back canonically (section 5.3
component recomposition). 100% ABNF validation — scheme, authority (userinfo /
IP-literal incl. IPv6 + RFC 6874 zone + IPvFuture / IPv4 dec-octets / reg-name,
port), all path forms (abempty / absolute / rootless / noscheme / empty),
query, fragment, and pct-encoded (`%HH`) checks.

Section 5 reference _resolution_ (merging a relative reference against a base
URI) is deliberately out of scope.

Only `regex` is used (explicitly allowed in domain/application by ADR 0002); all
splitting goes through named single-purpose regexes applied in an explicit
ordered sequence (ADR 0005).

## Layers

- `src/domain/` — the tree + grammar, split by concern:
  - `grammar.rs` — the named single-purpose regexes (ADR 0005), validators
    (`is_valid_scheme`, `is_valid_reg_name`, …) and the splitter accessors.
  - `ip.rs` — `IpLiteral`, `Ipv4Address`, `Ipv6Address` (8 hextets + RFC 6874
    zone; canonical compressed render).
  - `authority.rs` — `Authority { userinfo, host, port }`, `Host`
    (`RegName` / `Ipv4` / `IpLiteral`).
  - `path.rs` — `Path` (Abempty / Absolute / Rootless / Noscheme / Empty).
  - `reference.rs` — `UriReference` (`Absolute(Uri)` / `Relative(RelativeRef)`)
    and the `to_uri_string()` renderers (section 5.3 recomposition).
  - `builder.rs` — `Uri::builder()`: the validating construction side (each
    setter validates with the grammar validators; `build()` composes a tree
    whose render->parse round-trips; query values are pct-encoded where the
    charset disallows the char).
- `src/application.rs` — the use cases: `parse(&str) -> Result<UriReference, UriError>`,
  `render(&UriReference) -> String`, `percent_decode` / `percent_decode_str`,
  `query_pairs(&Uri)`.
- `src/adapters/serde_json.rs` — JSON codec for the tree (feature `serde-json`;
  serde derives on the tree behind feature `serde`).

## Conformance fixtures

The URI-string cases live in the shared `libs/testdata/uri/cases.json` — each
case is the input string plus its canonical `render`, the parsed `tree` as JSON,
or its typed `error` — so the TypeScript port runs the same table
(`tests/application.rs` loads it; the grammar-validator micro-tables in
`tests/domain/` stay in-code).

## Example

```rust
use dyn_rt_uri::application::{parse, query_pairs, render};
use dyn_rt_uri::domain::UriReference;

let uri = parse("dynrt://md-router-kernel/config?op=run#frag").unwrap();
assert_eq!(render(&uri), "dynrt://md-router-kernel/config?op=run#frag");

match &uri {
    UriReference::Absolute(u) => {
        assert_eq!(u.scheme, "dynrt");
        assert_eq!(u.authority.as_ref().unwrap().host.to_uri_string(), "md-router-kernel");
        assert_eq!(query_pairs(u).unwrap().unwrap(), vec![("op".to_string(), "run".to_string())]);
    }
    _ => unreachable!(),
}

// opaque URIs work too: mailto:ada@example.com -> rootless path, no authority
let mailto = parse("mailto:ada@example.com").unwrap();
assert_eq!(render(&mailto), "mailto:ada@example.com");

// invalid input is a typed error, never a panic
assert!(parse("dynrt://host:8a/x").is_err());
```

## Features

- `serde` — derive `Serialize`/`Deserialize` on the tree types.
- `serde-json` — `adapters::serde_json::{to_json, from_json}` codec.
