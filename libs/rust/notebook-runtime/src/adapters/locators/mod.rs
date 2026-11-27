//! Adapters implementing the `Locator` port, one file per locator.

pub mod fn_locator;
#[cfg(feature = "file-store")]
pub mod notebook_file_store;
