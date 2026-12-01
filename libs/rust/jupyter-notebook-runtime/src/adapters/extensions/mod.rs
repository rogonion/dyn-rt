//! Adapter implementations of the vendor protocol extensions (ADR 0018
//! `domain::extensions`): `kernel_registry` provides the in-memory
//! `KernelRegistryProvider` + the `ServerExtension` bridge that answers the
//! `dynrt.*_kernel_*` frames.

pub mod kernel_registry;

pub use kernel_registry::{InMemoryKernelRegistry, KernelRegistryExtension};
