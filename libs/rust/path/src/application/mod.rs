//! Application layer (imports domain only): the parse use cases in
//! [`parse`] and the registry registration use case in [`registry`].
//! (The registry itself is a domain port — there is no application layer
//! for it; implementations live in adapters.)

pub mod parse;
pub mod registry;

pub use parse::*;
pub use registry::*;
