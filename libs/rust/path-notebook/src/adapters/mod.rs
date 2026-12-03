//! Adapters, organized BY THE PORT THEY IMPLEMENT: `locators/`
//! (`CellRefLocator` — notebook-runtime's `Locator` port), `registry/`
//! (`ComposedPathNotebookRuntime` — the `PathNotebookRegistry` port), and
//! `polyglot.rs` at the root — a cross-port router implementing notebook-
//! runtime's `Locator` AND `KernelDispatcher` (kept as one file: the two
//! routers share the hint-stamping helpers). Re-exported flat.

pub mod locators;
pub mod polyglot;
pub mod registry;

pub use locators::*;
pub use polyglot::*;
pub use registry::*;
