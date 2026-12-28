// Reflect values are not Send/Sync, so the router Arc is not either — fine for the
// single-threaded in-process server (same as md-uri-router-kernel).
#![allow(clippy::arc_with_non_send_sync)]

//! The key-router-kernel kernel adapters for the jupyter-server
//! (ADR 0018/0019/0023/0024):
//!
//! - `default.rs` — [`DefaultKeyRouterKernel`], the default
//!   [`KeyRouterKernel`] adapter (the middleware over a shared
//!   `Arc<dyn LookupRegistry>` + router slot).
//! - [`KeyRouterProvisioner`] — serves the `key-router` kernelspec,
//!   launching `DefaultKeyRouterKernel` middlewares that share one
//!   [`LookupRegistry`] and one router slot.
//! - [`register_on`] — registers the spec on a `dyn-rt-md-uri-router-kernel`
//!   provisioner; its `uri_patterns` metadata seeds the router's
//!   `UriKernelRegistry`, so `dynrt://key-router-kernel/**` directives
//!   route here AND sessions can bind `key-router` directly.
//! - [`wire_router`] — after the server is composed, wires the
//!   `ServerKernelRouter` (over the server's kernel manager) into the
//!   provisioner's shared slot so resolved cells can be sent back to `dynrt`.

use async_trait::async_trait;
use std::sync::{Arc, Mutex};

use dyn_rt_jupyter_server::domain::server::{
    KernelBackend, KernelManager, KernelProvisioner, KernelSpec,
};
use dyn_rt_jupyter_server::error::ServerError;
use dyn_rt_md_uri_router_kernel::adapters::kernel::{
    MdUriRouterKernelProvisioner, ServerKernelRouter,
};
use dyn_rt_md_uri_router_kernel::domain::kernel::KernelRouter;
use dyn_rt_reflect::{EntityMap, entity_map};

pub mod default;

pub use default::*;

use crate::adapters::registry::DefaultLookupRegistry;
use crate::domain::kernel::KERNEL_AUTHORITY;
use crate::domain::processor::LookupRegistry;

/// The kernelspec name sessions can bind directly.
pub const KEY_ROUTER_SPEC_NAME: &str = "key-router";

/// The URI pattern the md-uri-router-kernel routes here:
/// `dynrt://key-router-kernel/**`.
pub const KEY_ROUTER_URI_PATTERN: &str = "dynrt://key-router-kernel/**";

/// Launches key-router-kernel middlewares sharing one [`LookupRegistry`]
/// and one router slot. Manage the registry through [`Self::registry`]; wire
/// the router after composing the server with [`wire_router`].
#[derive(Clone)]
pub struct KeyRouterProvisioner {
    registry: Arc<dyn LookupRegistry>,
    router: Arc<Mutex<Option<Arc<dyn KernelRouter>>>>,
}

impl Default for KeyRouterProvisioner {
    fn default() -> Self {
        Self::new(Arc::new(DefaultLookupRegistry::new()))
    }
}

impl KeyRouterProvisioner {
    pub fn new(registry: Arc<dyn LookupRegistry>) -> Self {
        KeyRouterProvisioner {
            registry,
            router: Arc::new(Mutex::new(None)),
        }
    }

    /// The shared lookup registry (register/remove/names through it — visible
    /// to every launched kernel, even after launch).
    pub fn registry(&self) -> &Arc<dyn LookupRegistry> {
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
            name: KEY_ROUTER_SPEC_NAME.to_string(),
            display_name: "Key router (dyn-rt)".to_string(),
            language: "markdown".to_string(),
            metadata: entity_map! {
                "uri_patterns" => vec![KEY_ROUTER_URI_PATTERN.to_string()],
                "formats" => vec!["toml".to_string(), "json".to_string(), "yaml".to_string()],
                "tags" => vec!["key-router".to_string(), "lookup".to_string()],
                "capabilities" => vec!["route".to_string()],
                "authority" => KERNEL_AUTHORITY.to_string(),
            },
        }
    }
}

#[async_trait(?Send)]
impl KernelProvisioner for KeyRouterProvisioner {
    fn list_specs(&self) -> Result<Vec<KernelSpec>, ServerError> {
        Ok(vec![Self::spec()])
    }

    async fn launch(
        &self,
        kernel_name: &str,
        _notebook_metadata: Option<EntityMap>,
    ) -> Result<Box<dyn KernelBackend>, ServerError> {
        if kernel_name != KEY_ROUTER_SPEC_NAME {
            return Err(ServerError::UnknownKernel {
                name: kernel_name.to_string(),
            });
        }
        Ok(Box::new(DefaultKeyRouterKernel::with_shared_router(
            self.registry.clone(),
            self.router.clone(),
        )))
    }
}

/// Registers the `key-router` spec on an md-uri-router-kernel
/// provisioner, so the `dynrt` router kernel can route lookup directives to it
/// (the spec's `uri_patterns` seed the shared router registry) and sessions can
/// bind `key-router` directly. Launched kernels share `provisioner`'s
/// registry and router slot — wire the router afterwards with [`wire_router`].
pub fn register_on(
    router_provisioner: &MdUriRouterKernelProvisioner,
    provisioner: &KeyRouterProvisioner,
) {
    let registry = provisioner.registry().clone();
    let router = provisioner.router.clone();
    router_provisioner
        .register_kernel(KeyRouterProvisioner::spec(), move || {
            Box::new(DefaultKeyRouterKernel::with_shared_router(
                registry.clone(),
                router.clone(),
            ))
        })
        .expect("key-router spec is valid");
}

/// Wires the server-side router (over any kernel manager — the composed
/// server's `kernels` by default) into every kernel the provisioner launches —
/// call after composing the server, e.g. after
/// [`dyn_rt_md_uri_router_kernel::adapters::kernel::compose_in_process_server`].
pub fn wire_router<M: KernelManager + Clone + 'static>(
    manager: &M,
    provisioner: &KeyRouterProvisioner,
) {
    provisioner.set_router(Arc::new(ServerKernelRouter::new(manager.clone())));
}
