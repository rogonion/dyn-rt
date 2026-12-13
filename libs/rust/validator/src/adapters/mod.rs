//! dyn-rt-validator adapters: the stack driver (serde_json is imported ONLY
//! in stack.rs, behind the format features — ADR 0002/0003).

#[cfg(any(feature = "toml", feature = "yaml", feature = "json"))]
pub mod stack;
