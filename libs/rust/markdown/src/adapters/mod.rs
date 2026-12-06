//! Adapters, by the port they implement: `pulldown_cmark.rs` — the
//! [`crate::domain::MarkdownParser`] port over the third-party `pulldown-cmark`
//! crate (feature `pulldown-cmark`; the ONLY place that crate is imported,
//! ADR 0002). Re-exported flat.

#[cfg(feature = "pulldown-cmark")]
pub mod pulldown_cmark;

#[cfg(feature = "pulldown-cmark")]
pub use pulldown_cmark::*;
