//! dyn-rt jsonpath module — one crate, hexagon inside (ADR 0007):
//!
//! - `domain/`: `parse` (the JSONPath AST + the [`domain::PathTokenizer`]
//!   port), `registry` (the [`domain::PathRegistry`] port + pattern/entry
//!   vocabulary), and `lineage` (the [`domain::LineageIndex`] port: family
//!   tree + score matching of registered patterns, with mutation hooks);
//!   std only + `dyn-rt-reflect`
//! - `application/`: `parse` (the parse use cases) and `registry`
//!   ([`application::register_path`]); imports domain only
//! - `adapters/`: `regex_tokenizer` (the only place `regex` is imported),
//!   `lineage_trie` (the default `LineageIndex`: segment trie + descent
//!   index) and `composed_registry` (the default `PathRegistry`: entries vec
//!   + lineage index wired through the hooks)

mod macros;

pub mod adapters;
pub mod application;
pub mod domain;

pub use adapters::{ComposedPathRegistry, RegexPathTokenizer, TrieLineageIndex};
pub use application::{parse::*, registry::*};
pub use domain::*;
