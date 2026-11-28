//! Adapters: the only place in the crate allowed to import `regex`
//! (ADR 0002/0007). Also home to the default [`crate::domain::LineageIndex`]
//! implementation.

pub mod lineage_trie;
pub mod regex_tokenizer;

pub use lineage_trie::*;
pub use regex_tokenizer::*;
