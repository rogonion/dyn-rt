//! Adapters for the md router kernel module, split by subdomain (ADR 0018/0019).
//! (The generic directive serde adapter lives in `dyn-rt-md-directive-old`;
//! this crate only keeps its kernel adapter.)

pub mod kernel;
