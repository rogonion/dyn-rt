//! dyn-rt uri module (ADR 0002/0007): a general-purpose **RFC 3986 (STD 66)** URI
//! parser. `application::parse` turns a string into the [`UriReference`] tree in
//! `domain` with 100% ABNF validation — scheme, authority (userinfo / IP-literal
//! incl. IPv6 + RFC 6874 zone + IPvFuture / IPv4 dec-octets / reg-name, port),
//! all path forms (abempty / absolute / rootless / noscheme / empty), query,
//! fragment, and pct-encoded (`%HH`) checks — and `application::render` (the
//! tree's `to_uri_string()`) renders it back canonically per section 5.3.
//!
//! Section 5 reference *resolution* (merging a relative reference against a
//! base URI) is deliberately out of scope: directive tags and lookups are
//! absolute URIs.
//!
//! Only `regex` is used (explicitly allowed in domain/application by ADR 0002);
//! the splitting is done with named single-purpose regexes in an explicit
//! ordered sequence (ADR 0005).
//!
//! - `domain` — the tree types (`UriReference`, `Uri`, `RelativeRef`,
//!   `Authority`, `Host`, `IpLiteral`, `Ipv4Address`, `Ipv6Address`, `Path`) +
//!   the grammar validators + `to_uri_string()` renderers.
//! - `application` — `parse`, `render`, `percent_decode`, `query_pairs`.
//! - `adapters::serde_json` — JSON codec for the tree (feature `serde-json`).

pub mod adapters;
pub mod application;
pub mod domain;
pub mod error;

pub use application::*;
pub use domain::*;
pub use error::UriError;
