//! The rust-fn-kernel adapter for the jupyter-server: a [`KernelProvisioner`]
//! launching `RustFnKernel`s under the `rust-fn` kernelspec, all sharing one
//! `Arc<FnRegistry>`. Plus a helper to register the spec on an md-router-kernel
//! provisioner (so the `dynrt` router kernel can route to it AND sessions can
//! bind `rust-fn` directly).

use std::sync::Arc;

use dyn_rt_jupyter_server::domain::server::{KernelBackend, KernelProvisioner, KernelSpec};
use dyn_rt_jupyter_server::error::ServerError;
use dyn_rt_reflect::{EntityMap, entity_map};

use crate::application::kernel::{FnRegistry, RustFnKernel};

/// The kernelspec name the rust-fn kernel answers to.
pub const RUST_FN_SPEC_NAME: &str = "rust-fn";

/// Launches `RustFnKernel`s sharing `registry`.
pub struct RustFnProvisioner {
    registry: Arc<FnRegistry>,
}

impl RustFnProvisioner {
    pub fn new(registry: Arc<FnRegistry>) -> Self {
        RustFnProvisioner { registry }
    }

    /// The shared registry (manage it here: register / remove / merge).
    pub fn registry(&self) -> &Arc<FnRegistry> {
        &self.registry
    }

    /// The kernelspec this provisioner serves.
    pub fn spec() -> KernelSpec {
        KernelSpec {
            name: RUST_FN_SPEC_NAME.to_string(),
            display_name: "Rust functions (dyn-rt)".to_string(),
            language: "rust".to_string(),
            metadata: entity_map! {
                "tags" => vec!["fn".to_string(), "local".to_string()],
                "capabilities" => vec!["execute".to_string(), "stream".to_string()],
            },
        }
    }
}

impl KernelProvisioner for RustFnProvisioner {
    fn list_specs(&self) -> Result<Vec<KernelSpec>, ServerError> {
        Ok(vec![Self::spec()])
    }

    fn launch(
        &self,
        kernel_name: &str,
        _notebook_metadata: Option<EntityMap>,
    ) -> Result<Box<dyn KernelBackend>, ServerError> {
        if kernel_name != RUST_FN_SPEC_NAME {
            return Err(ServerError::UnknownKernel {
                name: kernel_name.to_string(),
            });
        }
        Ok(Box::new(RustFnKernel::new(Some(self.registry.clone()))))
    }
}

/// Registers the `rust-fn` spec (sharing `registry`) on an md-router-kernel
/// provisioner, so the `dynrt` router kernel can route cells to it.
pub fn register_on(
    router_provisioner: &dyn_rt_md_router_kernel_old::adapters::kernel::MdRouterKernelProvisioner,
    registry: Arc<FnRegistry>,
) {
    router_provisioner.register_kernel(RustFnProvisioner::spec(), {
        let registry = registry.clone();
        move || Box::new(RustFnKernel::new(Some(registry.clone())))
    });
}
