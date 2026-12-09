// Reflect values are not Send/Sync, so the router Arc is not either — fine for the
// single-threaded in-process server (same as md-uri-router-kernel).
#![allow(clippy::arc_with_non_send_sync)]

//! The jsonpath-router-kernel adapters for the jupyter-server:
//!
//! - [`JsonPathRouterProvisioner`] — serves the `jsonpath-router` kernelspec,
//!   launching `JsonPathRouterKernel` middlewares that share one
//!   [`LookupRegistry`] and one router slot.
//! - [`register_on`] — registers the spec on a `dyn-rt-md-uri-router-kernel`
//!   provisioner; its `uri_patterns` metadata seeds the router's
//!   `UriKernelRegistry`, so `dynrt://jsonpath-router-kernel/**` directives
//!   route here AND sessions can bind `jsonpath-router` directly.
//! - [`wire_router`] — after the server is composed, wires the
//!   `ServerKernelRouter` (over the server's kernel manager) into the
//!   provisioner's shared slot so resolved cells can be sent back to `dynrt`.

use std::sync::{Arc, Mutex};

use dyn_rt_jupyter_server::adapters::server::inprocess::InProcessServer;
use dyn_rt_jupyter_server::domain::server::{KernelBackend, KernelProvisioner, KernelSpec};
use dyn_rt_jupyter_server::error::ServerError;
use dyn_rt_md_uri_router_kernel::adapters::kernel::{
    MdUriRouterKernelProvisioner, ServerKernelRouter,
};
use dyn_rt_md_uri_router_kernel::domain::kernel::KernelRouter;
use dyn_rt_reflect::{EntityMap, entity_map};

use crate::application::kernel::{JsonPathRouterKernel, LookupRegistry};
use crate::domain::kernel::KERNEL_AUTHORITY;

/// The kernelspec name sessions can bind directly.
pub const JSONPATH_ROUTER_SPEC_NAME: &str = "jsonpath-router";

/// The URI pattern the md-uri-router-kernel routes here:
/// `dynrt://jsonpath-router-kernel/**`.
pub const JSONPATH_ROUTER_URI_PATTERN: &str = "dynrt://jsonpath-router-kernel/**";

/// Launches jsonpath-router-kernel middlewares sharing one [`LookupRegistry`]
/// and one router slot. Manage the registry through [`Self::registry`]; wire
/// the router after composing the server with [`wire_router`].
#[derive(Clone)]
pub struct JsonPathRouterProvisioner {
    registry: LookupRegistry,
    router: Arc<Mutex<Option<Arc<dyn KernelRouter>>>>,
}

impl Default for JsonPathRouterProvisioner {
    fn default() -> Self {
        Self::new(LookupRegistry::new())
    }
}

impl JsonPathRouterProvisioner {
    pub fn new(registry: LookupRegistry) -> Self {
        JsonPathRouterProvisioner {
            registry,
            router: Arc::new(Mutex::new(None)),
        }
    }

    /// The shared lookup registry (register/remove/names through it — visible
    /// to every launched kernel, even after launch).
    pub fn registry(&self) -> &LookupRegistry {
        &self.registry
    }

    /// Wires the router the launched kernels use to send resolved cells back to
    /// the `dynrt` router.
    pub fn set_router(&self, router: Arc<dyn KernelRouter>) {
        *self.router.lock().expect("router lock") = Some(router);
    }

    /// The kernelspec this provisioner serves; its metadata declares the
    /// `uri_patterns` the md-uri-router-kernel registry seeds from.
    pub fn spec() -> KernelSpec {
        KernelSpec {
            name: JSONPATH_ROUTER_SPEC_NAME.to_string(),
            display_name: "JSONPath router (dyn-rt)".to_string(),
            language: "markdown".to_string(),
            metadata: entity_map! {
                "uri_patterns" => vec![JSONPATH_ROUTER_URI_PATTERN.to_string()],
                "formats" => vec!["toml".to_string(), "json".to_string(), "yaml".to_string()],
                "tags" => vec!["jsonpath".to_string(), "router".to_string()],
                "capabilities" => vec!["route".to_string()],
                "authority" => KERNEL_AUTHORITY.to_string(),
            },
        }
    }
}

impl KernelProvisioner for JsonPathRouterProvisioner {
    fn list_specs(&self) -> Result<Vec<KernelSpec>, ServerError> {
        Ok(vec![Self::spec()])
    }

    fn launch(
        &self,
        kernel_name: &str,
        _notebook_metadata: Option<EntityMap>,
    ) -> Result<Box<dyn KernelBackend>, ServerError> {
        if kernel_name != JSONPATH_ROUTER_SPEC_NAME {
            return Err(ServerError::UnknownKernel {
                name: kernel_name.to_string(),
            });
        }
        Ok(Box::new(JsonPathRouterKernel::with_shared_router(
            self.registry.clone(),
            self.router.clone(),
        )))
    }
}

/// Registers the `jsonpath-router` spec on an md-uri-router-kernel
/// provisioner, so the `dynrt` router kernel can route lookup directives to it
/// (the spec's `uri_patterns` seed the shared router registry) and sessions can
/// bind `jsonpath-router` directly. Launched kernels share `provisioner`'s
/// registry and router slot — wire the router afterwards with [`wire_router`].
pub fn register_on(
    router_provisioner: &MdUriRouterKernelProvisioner,
    provisioner: &JsonPathRouterProvisioner,
) {
    let registry = provisioner.registry().clone();
    let router = provisioner.router.clone();
    router_provisioner
        .register_kernel(JsonPathRouterProvisioner::spec(), move || {
            Box::new(JsonPathRouterKernel::with_shared_router(
                registry.clone(),
                router.clone(),
            ))
        })
        .expect("jsonpath-router spec is valid");
}

/// Wires the server-side router (over the server's kernel manager) into every
/// kernel the provisioner launches — call after
/// [`dyn_rt_md_uri_router_kernel::adapters::kernel::compose_in_process_server`].
pub fn wire_router(server: &InProcessServer, provisioner: &JsonPathRouterProvisioner) {
    provisioner.set_router(Arc::new(ServerKernelRouter::new(server.kernels.clone())));
}
