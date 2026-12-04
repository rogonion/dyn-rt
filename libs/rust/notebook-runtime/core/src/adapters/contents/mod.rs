//! Adapters implementing the `ContentsService` port (the curated content
//! store that proxies fetch-by-reference to the sources — ADR 0011 amendment
//! 18/19): `registry` (`ContentsRegistry`, the default searchable contents
//! registry with source-registry fallback) and `proxy` (`ProxyContents`, the
//! dumb default that only proxies to the sources). Consumer crates provide
//! their own contents (e.g. jsonpath-notebook's path-keyed store, the rust-fn
//! slug registry).

pub mod proxy;
pub mod registry;

pub use proxy::ProxyContents;
pub use registry::ContentsRegistry;
