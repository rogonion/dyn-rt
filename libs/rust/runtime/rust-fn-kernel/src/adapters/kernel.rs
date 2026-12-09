//! The rust-fn-kernel adapter for the jupyter-server (ADR 0018/0019): a
//! [`KernelProvisioner`] launching `RustFnKernel` leaves under the `rust-fn`
//! kernelspec, all sharing one `Arc<FnRegistry>` + `FnContext`. Plus
//! [`register_on`] to register the spec on a `dyn-rt-md-uri-router-kernel`
//! provisioner — its `uri_patterns` metadata seeds the router's
//! `UriKernelRegistry`, so the `dynrt` router kernel routes
//! `dynrt://rust-fn-kernel/**` directives here AND sessions can bind `rust-fn`
//! directly.

use std::sync::Arc;

use dyn_rt_jupyter_server::domain::server::{KernelBackend, KernelProvisioner, KernelSpec};
use dyn_rt_jupyter_server::error::ServerError;
use dyn_rt_md_uri_router_kernel::adapters::kernel::MdUriRouterKernelProvisioner;
use dyn_rt_reflect::{EntityMap, entity_map};

use crate::application::kernel::{FnContext, FnRegistry, RustFnKernel};
use crate::domain::kernel::KERNEL_AUTHORITY;

/// The kernelspec name the rust-fn kernel answers to.
pub const RUST_FN_SPEC_NAME: &str = "rust-fn";

/// The uri pattern under which all of this kernel's op directives live
/// (`dynrt://rust-fn-kernel/**` — invoke + ctx ops).
pub const RUST_FN_URI_PATTERN: &str = "dynrt://rust-fn-kernel/**";

/// Launches `RustFnKernel`s sharing `registry` and `ctx`.
pub struct RustFnProvisioner {
    registry: Arc<FnRegistry>,
    ctx: FnContext,
}

impl RustFnProvisioner {
    pub fn new(registry: Arc<FnRegistry>, ctx: FnContext) -> Self {
        RustFnProvisioner { registry, ctx }
    }

    /// The shared registry (manage it here: register / remove / merge —
    /// visible to every launched kernel, even after launch).
    pub fn registry(&self) -> &Arc<FnRegistry> {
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
            name: RUST_FN_SPEC_NAME.to_string(),
            display_name: "Rust functions (dyn-rt)".to_string(),
            language: "rust".to_string(),
            metadata: entity_map! {
                "uri_patterns" => vec![RUST_FN_URI_PATTERN.to_string()],
                "tags" => vec!["fn".to_string(), "local".to_string()],
                "capabilities" => vec!["execute".to_string(), "stream".to_string()],
                "authority" => KERNEL_AUTHORITY.to_string(),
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
        Ok(Box::new(RustFnKernel::new(
            Some(self.registry.clone()),
            Some(self.ctx.clone()),
        )))
    }
}

/// Registers the `rust-fn` spec on an md-uri-router-kernel provisioner, so the
/// `dynrt` router kernel can route to it (the spec's `uri_patterns` seed the
/// shared router registry) and sessions can bind `rust-fn` directly.
pub fn register_on(
    router_provisioner: &MdUriRouterKernelProvisioner,
    registry: Arc<FnRegistry>,
    ctx: FnContext,
) {
    router_provisioner
        .register_kernel(RustFnProvisioner::spec(), move || {
            Box::new(RustFnKernel::new(Some(registry.clone()), Some(ctx.clone())))
        })
        .expect("rust-fn spec is valid");
}
