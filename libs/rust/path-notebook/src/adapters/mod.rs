//! Adapters: the reference-based locator, the polyglot routers, and the
//! ready-made composed path-notebook runtime.

pub mod cell_ref;
pub mod composed;
pub mod polyglot;

pub use cell_ref::*;
pub use composed::*;
pub use polyglot::*;
