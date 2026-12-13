//! `flattener` subdomain: convert nested objects/collections into a
//! `rows::RowTable` — a row-map table keyed by `address::RowKey` columns
//! (port of go-metadatamodel/flattener, pivoted onto `rows`).

pub mod application;
pub mod domain;

pub use application::*;
pub use domain::*;
