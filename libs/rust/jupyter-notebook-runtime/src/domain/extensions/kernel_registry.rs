//! The KERNEL-REGISTRY extension (ADR 0018): a server-level provider port for
//! dynamically managing which kernels the server can launch — register, remove,
//! enable/disable — so the server does not need to come pre-baked with a fixed
//! kernelspec set. Exposed on the wire as the vendor `dynrt.*_kernel_*`
//! msg_types (Side::Server — never forwarded to a kernel); in-program, a
//! server adapter can also hold the provider directly.

use async_trait::async_trait;

use super::error::KernelRegistryError;
use crate::domain::models::KernelSpec;

/// Dynamic kernel registry provider. Implementations back the vendor
/// `dynrt.register_kernel_request` / `dynrt.remove_kernel_request` /
/// `dynrt.set_kernel_enabled_request` / `dynrt.list_kernels_request` frames
/// (see `adapters::extensions::kernel_registry::KernelRegistryExtension`) and
/// typically also serve as the `KernelProvisioner` (`list_specs` = enabled
/// specs, `launch` = boot the named backend).
#[async_trait(?Send)]
pub trait KernelRegistryProvider {
    /// All registered kernel specs (enabled and disabled), in registration
    /// order where the impl preserves it.
    async fn list(&self) -> Result<Vec<KernelSpec>, KernelRegistryError>;

    /// Register (or replace) a kernel spec. Re-registering an existing name
    /// with `replace = false` is [`KernelRegistryError::KernelExists`].
    async fn register(&self, spec: KernelSpec, replace: bool) -> Result<(), KernelRegistryError>;

    /// Remove a kernel spec entirely.
    async fn remove(&self, name: &str) -> Result<(), KernelRegistryError>;

    /// Enable/disable a kernel spec (a disabled spec is listed but not
    /// launchable: [`KernelRegistryError::KernelDisabled`]).
    async fn set_enabled(&self, name: &str, enabled: bool) -> Result<(), KernelRegistryError>;

    /// Whether the named spec is registered AND enabled.
    async fn is_enabled(&self, name: &str) -> Result<bool, KernelRegistryError>;
}
