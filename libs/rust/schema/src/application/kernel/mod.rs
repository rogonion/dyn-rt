//! Local fallback execution: the default TypeInfo-based converter/validator
//! (a local kernel for when no registry entry matches).

pub mod convert;
pub mod validate;

pub use convert::*;
pub use validate::*;
