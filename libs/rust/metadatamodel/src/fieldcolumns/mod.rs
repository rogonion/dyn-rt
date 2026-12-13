//! `fieldcolumns` subdomain: the metadata model's fields as columns of a flat
//! table, keyed by `address::RowKey` with the read order in a separate vec
//! (port of go-metadatamodel/fieldcolumns, redone around RowKeys).

pub mod application;
pub mod domain;

pub use application::*;
pub use domain::*;
