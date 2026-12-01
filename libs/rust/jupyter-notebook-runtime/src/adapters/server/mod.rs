//! Server-hub adapters, grouped by what is general vs fn/notebook-specific:
//! `composed` is the GENERAL transport-agnostic hub (any provisioner/contents/
//! extensions — add another server transport by wrapping `ComposedChannel`);
//! `file_store` (feature `file-store`) is the fn/notebook-file-specific side —
//! it reads raw nbformat v4 `.ipynb` files, validating them at the file
//! boundary against the OFFICIAL nbformat v4 JSON Schema.

pub mod composed;
#[cfg(feature = "file-store")]
pub mod file_store;

pub use composed::{ComposedChannel, ComposedServer, InMemoryContents};
