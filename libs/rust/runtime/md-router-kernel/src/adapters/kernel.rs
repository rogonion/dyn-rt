// Reflect values are not Send/Sync, so the router Arc is not either — fine for the
// single-threaded in-process server (same as DefaultKernelManager).
#![allow(clippy::arc_with_non_send_sync)]

//! The md-router-kernel adapters for the jupyter-server:
//!
//! - [`ServerKernelRouter`] — the [`KernelRouter`] port over the server's
//!   `DefaultKernelManager`: downstream kernels are ordinary server kernels
//!   (start-or-get by spec name, then the normal dispatch path).
//! - [`MdRouterKernelProvisioner`] — launches `MdRouterKernel` proxies for the `dynrt`
//!   spec and delegates any other registered spec (rust-fn, …) to its
//!   factory, so those kernels are also directly session-addressable.
//! - [`compose_in_process_server`] — wires the two together (the provisioner
//!   needs the manager as its router; the manager needs the provisioner).

// Reflect values are not Send/Sync, so the router Arc is not either — fine
use std::sync::{Arc, Mutex};

use dyn_rt_jupyter_protocol::domain::Message;
use dyn_rt_jupyter_server::adapters::server::inprocess::InProcessServer;
use dyn_rt_jupyter_server::application::server::DefaultKernelManager;
use dyn_rt_jupyter_server::domain::server::{
    ExecutionContext, KernelBackend, KernelProvisioner, KernelReply, KernelSpec,
};
use dyn_rt_jupyter_server::error::ServerError;
use dyn_rt_reflect::{EntityMap, entity_map};

use crate::application::kernel::{KERNEL_SPEC_NAME, MdRouterKernel};
use crate::domain::kernel::KernelRouter;

/// A factory producing one fresh kernel backend per launch.
pub type BackendFactory = Box<dyn Fn() -> Box<dyn KernelBackend> + Send + Sync>;

/// The [`KernelRouter`] port over the jupyter-server's kernel manager.
pub struct ServerKernelRouter {
    manager: DefaultKernelManager,
}

impl ServerKernelRouter {
    pub fn new(manager: DefaultKernelManager) -> Self {
        ServerKernelRouter { manager }
    }
}

impl KernelRouter for ServerKernelRouter {
    fn list_specs(&self) -> Result<Vec<KernelSpec>, ServerError> {
        self.manager.list_specs()
    }

    fn route(
        &self,
        kernel_name: &str,
        message: Message,
        ctx: &ExecutionContext,
    ) -> Result<KernelReply, ServerError> {
        self.manager.dispatch_by_name(kernel_name, message, ctx)
    }
}

/// Shared provisioner state (the provisioner is cloned into the server and
/// kept by the caller to wire the router afterwards).
struct ProvisionerState {
    spec_name: String,
    router: Option<Arc<dyn KernelRouter>>,
    default_kernel: Option<String>,
    extras: Vec<(KernelSpec, BackendFactory)>,
}

/// Launches md-router-kernel proxies under the `dynrt` spec; other registered specs
/// (rust-fn, jsonpath-notebook, …) launch through their factories and are
/// directly addressable by the server as normal kernels.
#[derive(Clone)]
pub struct MdRouterKernelProvisioner {
    state: Arc<Mutex<ProvisionerState>>,
}

impl Default for MdRouterKernelProvisioner {
    fn default() -> Self {
        MdRouterKernelProvisioner::new()
    }
}

impl MdRouterKernelProvisioner {
    pub fn new() -> Self {
        MdRouterKernelProvisioner {
            state: Arc::new(Mutex::new(ProvisionerState {
                spec_name: KERNEL_SPEC_NAME.to_string(),
                router: None,
                default_kernel: None,
                extras: Vec::new(),
            })),
        }
    }

    /// Wires the server-side router the md router kernel proxies into (call after the
    /// server is built — see [`compose_in_process_server`]).
    pub fn set_router(&self, router: Arc<dyn KernelRouter>) {
        self.state.lock().expect("state lock").router = Some(router);
    }

    /// Sets the default kernelspec for cells without a config snippet.
    pub fn set_default_kernel(&self, name: &str) {
        self.state.lock().expect("state lock").default_kernel = Some(name.to_string());
    }

    /// Registers another kernelspec (e.g. `rust-fn`) with a factory — the
    /// server can then launch it directly AND the md router kernel can route to it.
    pub fn register_kernel(
        &self,
        spec: KernelSpec,
        factory: impl Fn() -> Box<dyn KernelBackend> + Send + Sync + 'static,
    ) {
        self.state
            .lock()
            .expect("state lock")
            .extras
            .push((spec, Box::new(factory)));
    }
}

impl KernelProvisioner for MdRouterKernelProvisioner {
    fn list_specs(&self) -> Result<Vec<KernelSpec>, ServerError> {
        let state = self.state.lock().expect("state lock");
        let mut specs = vec![KernelSpec {
            name: state.spec_name.clone(),
            display_name: "dyn-rt (markdown proxy kernel)".to_string(),
            language: "markdown".to_string(),
            metadata: entity_map! {
                "directive_prefix" => "dynrt.".to_string(),
                "config_key" => "md-router-kernel.config".to_string(),
            },
        }];
        specs.extend(state.extras.iter().map(|(spec, _)| spec.clone()));
        Ok(specs)
    }

    fn launch(
        &self,
        kernel_name: &str,
        _notebook_metadata: Option<EntityMap>,
    ) -> Result<Box<dyn KernelBackend>, ServerError> {
        let state = self.state.lock().expect("state lock");
        if kernel_name == state.spec_name {
            let router = state.router.clone().ok_or_else(|| {
                ServerError::Adapter(
                    "md-router-kernel provisioner has no router wired (use compose_in_process_server)"
                        .to_string()
                        .into(),
                )
            })?;
            return Ok(Box::new(MdRouterKernel::new(
                router,
                state.default_kernel.clone(),
            )));
        }
        if let Some((_, factory)) = state
            .extras
            .iter()
            .find(|(spec, _)| spec.name == kernel_name)
        {
            return Ok(factory());
        }
        Err(ServerError::UnknownKernel {
            name: kernel_name.to_string(),
        })
    }
}

/// Builds an [`InProcessServer`] whose provisioner serves the `dynrt` md-router-kernel
/// proxy plus any specs registered on `provisioner`, with the router wired.
pub fn compose_in_process_server(provisioner: MdRouterKernelProvisioner) -> InProcessServer {
    let server = InProcessServer::new(Box::new(provisioner.clone()));
    provisioner.set_router(Arc::new(ServerKernelRouter::new(server.kernels.clone())));
    server
}
