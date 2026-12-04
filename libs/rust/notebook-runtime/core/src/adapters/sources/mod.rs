//! Adapters implementing the `SourceService` port, one file per source:
//! `cell_ref` (`CellRefSource` — the generic inline-`cell` source), `registry`
//! (`SourceRegistry` — the DEFAULT searchable source registry/router), `shared`
//! (`SharedSource` — share one source, e.g. the rust-fn `FnSource` with its
//! registry, across several runtimes) and, behind `file-store`,
//! `notebook_file_store`. (The fn source itself lives in the `dyn-rt-rust-fn`
//! crate — ADR 0011 amendment 12.)

pub mod cell_ref;
pub mod registry;
pub mod shared;

#[cfg(feature = "file-store")]
pub mod notebook_file_store;

pub use cell_ref::{CELL_REF_ID, CellRefSource, REF_CELL_INLINE};
pub use registry::SourceRegistry;
pub use shared::SharedSource;
