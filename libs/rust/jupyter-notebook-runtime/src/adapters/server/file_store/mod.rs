//! The fn/notebook-file-specific server adapters (feature `file-store`):
//! `locators` (`NotebookFileStoreLocator`, a `Locator` over raw `.ipynb`
//! files) and `nbformat` (the official nbformat v4 JSON Schema assets +
//! validation, and the JSON↔reflect bridge).

pub mod locators;
pub mod nbformat;

pub use locators::NotebookFileStoreLocator;
