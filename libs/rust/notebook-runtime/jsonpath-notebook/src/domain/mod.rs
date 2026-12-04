//! Domain layer, organized BY PORT: `reference.rs` — the shared reference
//! vocabulary (keys, schemes); `contents.rs` — the single
//! [`PathContentsService`] port (the contents store + runtime, with its
//! default use cases; extends the core `ContentsService` port). Re-exported
//! flat.

pub mod contents;
pub mod reference;

pub use contents::*;
pub use reference::*;
