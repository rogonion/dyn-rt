//! Adapters implementing the `Locator` port, one file per locator.
//! (The fn locator lives in the `dyn-rt-rust-fn` crate — ADR 0011 amendment 12.)

#[cfg(feature = "file-store")]
pub mod notebook_file_store;
