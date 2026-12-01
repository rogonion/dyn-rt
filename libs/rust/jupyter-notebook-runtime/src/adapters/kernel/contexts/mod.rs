//! Context adapter impls for the in-process execution core.

pub mod map;
pub mod overlay;

pub use map::MapContext;
pub use overlay::OverlayContext;
