//! dyn-rt path module — one crate, hexagon inside (ADR 0007):
//!
//! - `domain/`: `parse` (the JSONPath AST + the [`domain::PathTokenizer`]
//!   port), `registry` ([`domain::PathRegistry`] — a named, insertion-ordered
//!   store of canonical path patterns; entries only), and `lineage` (the
//!   [`domain::LineageIndex`] port: family tree + score matching of registered
//!   patterns, with mutation hooks); std only + `dyn-rt-reflect`
//! - `application/`: `parse` (the parse use cases), `registry`
//!   ([`application::register_path`]), `lineage` (driving a `LineageIndex`
//!   from registry mutations); imports domain only
//! - `adapters/`: `regex_tokenizer` (the only place `regex` is imported) and
//!   `lineage_trie` (the default `LineageIndex`: segment trie + descent index)

mod macros;

pub mod adapters;
pub mod application;
pub mod domain;

pub use adapters::{RegexPathTokenizer, TrieLineageIndex};
pub use application::{lineage::*, parse::*, registry::*};
pub use domain::*;
