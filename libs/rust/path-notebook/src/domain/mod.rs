//! Domain layer, organized BY PORT: `reference.rs` — the shared reference
//! vocabulary (keys, schemes); `registry.rs` — the single
//! [`PathNotebookRegistry`] port (with its default use cases). Re-exported
//! flat.

pub mod reference;
pub mod registry;

pub use reference::*;
pub use registry::*;
