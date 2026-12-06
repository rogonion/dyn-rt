//! Built-in adapters: `impl Reflect` for the std types, organized by the
//! shape-trait category they implement. Each category folder holds one file
//! per type; shared declarative macros live in the category `mod.rs`.

pub mod r#enum;
pub mod indirection;
pub mod map;
pub mod scalar;
pub mod sequence;
pub mod r#struct;
pub mod unknown;
