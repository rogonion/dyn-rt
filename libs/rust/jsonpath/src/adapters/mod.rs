//! Adapters: the only place in the crate allowed to import `regex`
//! (ADR 0002/0007). Also home to the [`crate::domain::PathRegistry`] and
//! [`crate::domain::LineageIndex`] implementations.

pub mod composed_registry;
pub mod lineage_trie;
pub mod regex_tokenizer;

pub use composed_registry::*;
pub use lineage_trie::*;
pub use regex_tokenizer::*;
