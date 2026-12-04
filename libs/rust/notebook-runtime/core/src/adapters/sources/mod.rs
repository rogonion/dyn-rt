//! Adapters implementing the `SourceService` port, one file per source:
//! `shared` (`SharedSource` — share one source, e.g. the rust-fn `FnSource`
//! with its registry, across several runtimes) and, behind `file-store`,
//! `notebook_file_store`. (The fn source itself lives in the `dyn-rt-rust-fn`
//! crate — ADR 0011 amendment 12.)

pub mod shared;

#[cfg(feature = "file-store")]
pub mod notebook_file_store;

pub use shared::SharedSource;
