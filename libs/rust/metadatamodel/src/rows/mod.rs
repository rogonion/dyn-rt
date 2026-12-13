//! `rows` subdomain: the row-map table ([`RowTable`]) — a 2D table whose rows
//! are key→cell maps (column key = the flattened `address::RowKey`), with the
//! column read order held separately and stack/queue-style single-row
//! management (push front/back/at index, pop front/back/at index, flush) —
//! plus conversions from/to the positional 2D form and streaming
//! writer/reader. The flattener sinks into a `RowTable`; the unflattener
//! stages from one.

pub mod application;
pub mod domain;

pub use application::*;
pub use domain::*;
