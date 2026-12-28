//! Adapters for the md-uri-router-kernel module, split by subdomain
//! (ADR 0018/0019/0024): the DEFAULT kernel adapters live in `kernel/`; the
//! generic directive machinery lives in `dyn-rt-md-directive`. This crate keeps
//! the envelope cache (the only place serde_json is imported, behind the
//! `serde-json` feature — ADR 0002/0003).

pub mod kernel;

#[cfg(feature = "serde-json")]
pub mod envelope_cache;
