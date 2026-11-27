//! Adapters implementing the `Locator` port, one file per locator.

#[cfg(feature = "file-store")]
pub mod file_store;
pub mod fn_locator;
