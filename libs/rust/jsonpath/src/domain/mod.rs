//! Domain layer: the JSONPath AST and the [`PathTokenizer`] port in
//! [`parse`], the ordered path-entry [`PathRegistry`] in [`registry`], and
//! the [`LineageIndex`] port (family tree + score matching) in [`lineage`].
//! All are re-exported flat, so `dyn_rt_jsonpath::domain::X` keeps working
//! regardless of the file split.

pub mod lineage;
pub mod parse;
pub mod registry;

pub use lineage::*;
pub use parse::*;
pub use registry::*;
