//! Domain layer (std only): the JSONPath AST and the [`PathTokenizer`] port
//! in [`parse`], and the canonical path-pattern [`PathRegistry`] in
//! [`registry`]. Both are re-exported flat, so `dyn_rt_path::domain::X`
//! keeps working regardless of the file split.

pub mod parse;
pub mod registry;

pub use parse::*;
pub use registry::*;
