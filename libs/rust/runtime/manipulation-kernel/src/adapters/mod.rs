//! dyn-rt-manipulation-kernel adapters: typed directive builders (serde is
//! imported ONLY here — ADR 0002/0003).

#[cfg(any(feature = "toml", feature = "yaml", feature = "json"))]
pub mod directives;
