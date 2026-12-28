//! The fn-kernel kernel adapters for the jupyter-server (ADR 0018/0019/0024):
//!
//! - `default.rs` — [`DefaultFnKernel`], the default [`FnKernel`] adapter (the
//!   leaf kernel over a shared `Arc<dyn FnRegistry>` + `FnContext`).
//! - [`FnKernelProvisioner`] — a [`KernelProvisioner`] launching
//!   `DefaultFnKernel` leaves under the `fn` kernelspec, all sharing one
//!   registry + ctx. Plus [`register_on`] to register the spec on a
//!   `dyn-rt-md-uri-router-kernel` provisioner — its `uri_patterns` metadata
//!   seeds the router's `UriKernelRegistry`, so the `dynrt` router kernel
//!   routes `dynrt://fn-kernel/**` directives here AND sessions can bind
//!   `fn` directly.

use async_trait::async_trait;
use std::sync::Arc;

use dyn_rt_jupyter_server::domain::server::{KernelBackend, KernelProvisioner, KernelSpec};
use dyn_rt_jupyter_server::error::ServerError;
use dyn_rt_md_uri_router_kernel::adapters::kernel::MdUriRouterKernelProvisioner;
use dyn_rt_reflect::{EntityMap, entity_map};

pub mod default;

pub use default::*;

use crate::domain::ctx::FnContext;
use crate::domain::kernel::{FnRegistry, KERNEL_AUTHORITY};

/// The kernelspec name the fn kernel answers to.
pub const FN_SPEC_NAME: &str = "fn";

/// The uri pattern under which all of this kernel's op directives live
/// (`dynrt://fn-kernel/**` — invoke + ctx ops).
pub const FN_URI_PATTERN: &str = "dynrt://fn-kernel/**";

/// Launches `DefaultFnKernel`s sharing `registry` and `ctx`.
pub struct FnKernelProvisioner {
    registry: Arc<dyn FnRegistry>,
    ctx: FnContext,
}

impl FnKernelProvisioner {
    pub fn new(registry: Arc<dyn FnRegistry>, ctx: FnContext) -> Self {
        FnKernelProvisioner { registry, ctx }
    }

    /// The shared registry (manage it here: register / remove / merge —
    /// visible to every launched kernel, even after launch).
    pub fn registry(&self) -> &Arc<dyn FnRegistry> {
        &self.registry
    }

    /// The shared session context.
    pub fn ctx(&self) -> &FnContext {
        &self.ctx
    }

    /// The kernelspec this provisioner serves; its metadata declares the
    /// `uri_patterns` the router registry seeds from.
    pub fn spec() -> KernelSpec {
        KernelSpec {
            name: FN_SPEC_NAME.to_string(),
            display_name: "Rust functions (dyn-rt)".to_string(),
            language: "rust".to_string(),
            metadata: entity_map! {
                "uri_patterns" => vec![FN_URI_PATTERN.to_string()],
                "tags" => vec!["fn".to_string(), "local".to_string()],
                "capabilities" => vec!["execute".to_string(), "stream".to_string()],
                "authority" => KERNEL_AUTHORITY.to_string(),
            },
        }
    }
}

#[async_trait(?Send)]
impl KernelProvisioner for FnKernelProvisioner {
    fn list_specs(&self) -> Result<Vec<KernelSpec>, ServerError> {
        Ok(vec![Self::spec()])
    }

    async fn launch(
        &self,
        kernel_name: &str,
        _notebook_metadata: Option<EntityMap>,
    ) -> Result<Box<dyn KernelBackend>, ServerError> {
        if kernel_name != FN_SPEC_NAME {
            return Err(ServerError::UnknownKernel {
                name: kernel_name.to_string(),
            });
        }
        Ok(Box::new(DefaultFnKernel::new(
            Some(self.registry.clone()),
            Some(self.ctx.clone()),
        )))
    }
}

/// Registers the `rust-fn` spec on an md-uri-router-kernel provisioner, so the
/// `dynrt` router kernel can route to it (the spec's `uri_patterns` seed the
/// shared router registry) and sessions can bind `fn` directly.
pub fn register_on(
    router_provisioner: &MdUriRouterKernelProvisioner,
    registry: Arc<dyn FnRegistry>,
    ctx: FnContext,
) {
    router_provisioner
        .register_kernel(FnKernelProvisioner::spec(), move || {
            Box::new(DefaultFnKernel::new(
                Some(registry.clone()),
                Some(ctx.clone()),
            ))
        })
        .expect("rust-fn spec is valid");
}
