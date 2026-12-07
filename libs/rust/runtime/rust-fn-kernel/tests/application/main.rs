//! Application-layer suites for rust-fn-kernel (ADR 0004/0009), mirroring
//! `src/application/kernel/`.

#[path = "../common/mod.rs"]
mod common;

mod invoke;
mod registry;
mod rust_fn_kernel;
