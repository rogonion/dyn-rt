//! Server-hub adapters. `locators`/`nbformat` (feature `file-store`) read raw
//! nbformat v4 `.ipynb` files, validating them at the file boundary against
//! the OFFICIAL nbformat v4 JSON Schema.

#[cfg(feature = "file-store")]
pub mod locators;
#[cfg(feature = "file-store")]
pub mod nbformat;
