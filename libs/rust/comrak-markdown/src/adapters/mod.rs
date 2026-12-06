//! Adapters for the comrak-markdown module: `comrak.rs` — the
//! [`crate::domain::MarkdownParser`] port over the comrak crate (the domain
//! AST itself is comrak's, so the adapter is thin). Re-exported flat.

pub mod comrak;

pub use comrak::*;
