//! Kernel-face adapters: just the `fn` kernel backend (feature `fn`) — a pure
//! `KernelBackend` whose only state is an fn registry. (The absorbed
//! execution-core adapters are deleted per ADR 0018 amendment 3.)

#[cfg(feature = "fn")]
pub mod fn_backend;
