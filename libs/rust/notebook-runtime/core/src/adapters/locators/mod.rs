//! Adapters implementing the `Locator` port, one file per locator:
//! `shared` (`SharedLocator` — share one locator, e.g. the rust-fn `FnLocator`
//! with its registry, across several runtimes) and, behind `file-store`,
//! `notebook_file_store`. (The fn locator itself lives in the `dyn-rt-rust-fn`
//! crate — ADR 0011 amendment 12.)

pub mod shared;

#[cfg(feature = "file-store")]
pub mod notebook_file_store;

pub use shared::SharedLocator;
