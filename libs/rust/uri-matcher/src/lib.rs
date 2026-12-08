//! dyn-rt uri-matcher module (ADR 0002/0007): a **general-purpose URI pattern
//! matching engine** over the RFC 3986 trees of `dyn-rt-uri`. It knows nothing
//! about kernels, markdown, or dyn-rt directives — it is a pure
//! pattern-string → tree → match engine, so any module (a kernel router, a
//! topic router, a CLI matcher) can bind patterns to its own registries.
//!
//! Pattern grammar (zenoh-style key expressions, extended with `{a,b}` XOR
//! alternation — see `domain` docs):
//!
//! ```text
//! dynrt://md-uri-router-kernel/config     literal scheme + authority + path
//! dynrt://**                              any authority, any depth
//! dynrt://h/{config,invoke}               XOR alternation inside a segment
//! mailto:*@gmail.com                      `*` substring inside an opaque chunk
//! *:/*?*                                  any scheme, one-segment path
//! dynrt://h/config?op=run                 ?query / #frag match exactly when
//!                                         present, wildcard when absent
//! ```
//!
//! - `domain` — the pattern tree (`UriPattern`, `ChunkPattern`,
//!   `SegmentPattern`, `SchemePattern`) + chunk parsing/compilation + the
//!   canonical `to_pattern_string()` re-render.
//! - `application` — `parse_pattern`, `matches`, `matches_str` (structural
//!   matching against a parsed `dyn_rt_uri::Uri`).
//! - `adapters::serde_json` — JSON codec for pattern trees (feature
//!   `serde-json`).
//!
//! Only `dyn-rt-uri` + `regex` are used (both explicitly allowed in
//! domain/application by ADR 0002); splitting is done with named
//! single-purpose regexes in an explicit ordered sequence (ADR 0005).

pub mod adapters;
pub mod application;
pub mod domain;
pub mod error;

pub use application::*;
pub use domain::*;
pub use error::UriPatternError;
