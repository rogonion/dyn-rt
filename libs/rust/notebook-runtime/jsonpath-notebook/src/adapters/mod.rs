//! Adapters, organized BY THE PORT THEY IMPLEMENT: `locators/`
//! (`CellRefLocator` — notebook-runtime's `Locator` port) and `registry/`
//! (`ComposedPathNotebookRuntime` — the `PathNotebookRegistry` port). There is
//! NO router adapter here: routing on the reference/cell hint arrays lives in
//! notebook-runtime's one default runtime, `ComposedNotebookRuntime` (ADR
//! 0011 amendment 11), which each `ComposedPathNotebookRuntime` holds and
//! exposes via `PathNotebookRegistry::runtime()`. Re-exported flat.

pub mod locators;
pub mod registry;

pub use locators::*;
pub use registry::*;
