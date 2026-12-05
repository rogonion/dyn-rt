//! `unflattener` subdomain: convert a `rows::RowTable` (cells read by RowKey)
//! back into a nested collection (port of go-metadatamodel/unflattener,
//! pivoted onto `rows`).

pub mod application;
pub mod domain;

pub use application::*;
pub use domain::*;
