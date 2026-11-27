//! dyn-rt path module — one crate, hexagon inside (ADR 0007):
//!
//! - `domain/`: `parse` (the JSONPath AST + the [`domain::PathTokenizer`]
//!   port) and `registry` ([`domain::PathRegistry`] — a named registry of
//!   canonical path patterns with kind-aware matching, tree relations and
//!   configured find); std only
//! - `application/`: `parse` (the parse use cases) and `registry`
//!   ([`application::register_path`]); imports domain only
//! - `adapters/`: `regex_tokenizer` — the only place `regex` is imported

mod macros;

pub mod adapters;
pub mod application;
pub mod domain;

pub use adapters::RegexPathTokenizer;
pub use application::{extract_segment, parse_path, register_path};
pub use domain::*;
