//! Adapters implementing the `KernelDispatcher` port (the kernel-side
//! registry/proxy — ADR 0011 amendment 19): `registry` (`KernelRegistry`, the
//! default searchable kernel registry). The leaf `Kernel` impls live in the
//! backend crates (e.g. the rust-fn crate's `FnKernel`) and in the testkit.

pub mod registry;

pub use registry::KernelRegistry;
