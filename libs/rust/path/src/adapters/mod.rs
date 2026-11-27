//! Adapters: the only place in the crate allowed to import `regex`
//! (ADR 0002/0007).

pub mod regex_tokenizer;

pub use regex_tokenizer::*;
