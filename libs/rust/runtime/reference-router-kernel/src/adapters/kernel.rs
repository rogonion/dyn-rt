//! The reference-router-kernel adapter for the jupyter-server: a
//! [`KernelProvisioner`] launching `ReferenceRouterKernel`s under the
//! `reference-router` kernelspec, plus `register_on` to plug the spec into an
//! md-router-kernel provisioner (so the `dynrt` router can route lookup cells
//! to it AND sessions can bind it directly). The server handles (kernel
//! manager as router, contents service) are wired after the composed server is
//! built, via [`ReferenceRouterProvisioner::set_server`].

// Reflect values are not Send/Sync, so the provisioner Arc is not either — fine
// for the single-threaded in-process server (same as md-router-kernel).
#![allow(clippy::arc_with_non_send_sync)]

use std::sync::{Arc, Mutex};

use dyn_rt_jupyter_server::adapters::server::inprocess::InProcessServer;
use dyn_rt_jupyter_server::application::server::DefaultKernelManager;
use dyn_rt_jupyter_server::domain::server::{
    ContentsService, KernelBackend, KernelProvisioner, KernelSpec,
};
use dyn_rt_jupyter_server::error::ServerError;
use dyn_rt_md_router_kernel_old::adapters::kernel::{MdRouterKernelProvisioner, ServerKernelRouter};
use dyn_rt_md_router_kernel_old::domain::kernel::KernelRouter;
use dyn_rt_reflect::{EntityMap, entity_map};

use crate::application::kernel::{ReferenceRegistry, ReferenceRouterKernel};

/// The kernelspec name the reference router answers to.
pub const REFERENCE_ROUTER_SPEC_NAME: &str = "reference-router";

struct ProvisionerState {
    registry: Arc<ReferenceRegistry>,
    default_db: Option<String>,
    /// (kernel manager as router, contents service) wired after compose.
    server: Option<(DefaultKernelManager, Arc<dyn ContentsService>)>,
}

/// Launches `ReferenceRouterKernel`s sharing one `ReferenceRegistry`.
#[derive(Clone)]
pub struct ReferenceRouterProvisioner {
    state: Arc<Mutex<ProvisionerState>>,
}

impl ReferenceRouterProvisioner {
    pub fn new(registry: Arc<ReferenceRegistry>, default_db: Option<String>) -> Self {
        ReferenceRouterProvisioner {
            state: Arc::new(Mutex::new(ProvisionerState {
                registry,
                default_db,
                server: None,
            })),
        }
    }

    /// The shared provider registry.
    pub fn registry(&self) -> Arc<ReferenceRegistry> {
        self.state.lock().expect("state lock").registry.clone()
    }

    /// Wires the server handles (call after the composed server is built).
    pub fn set_server(&self, server: &InProcessServer) {
        let mut state = self.state.lock().expect("state lock");
        state.server = Some((server.kernels.clone(), Arc::new(server.contents.clone())));
    }

    /// The kernelspec this provisioner serves.
    pub fn spec() -> KernelSpec {
        KernelSpec {
            name: REFERENCE_ROUTER_SPEC_NAME.to_string(),
            display_name: "Reference router (dyn-rt)".to_string(),
            language: "markdown".to_string(),
            metadata: entity_map! {
                "tags" => vec!["lookup".to_string(), "path".to_string()],
                "capabilities" => vec!["resolve".to_string(), "run".to_string()],
            },
        }
    }
}

impl KernelProvisioner for ReferenceRouterProvisioner {
    fn list_specs(&self) -> Result<Vec<KernelSpec>, ServerError> {
        Ok(vec![Self::spec()])
    }

    fn launch(
        &self,
        kernel_name: &str,
        _notebook_metadata: Option<EntityMap>,
    ) -> Result<Box<dyn KernelBackend>, ServerError> {
        if kernel_name != REFERENCE_ROUTER_SPEC_NAME {
            return Err(ServerError::UnknownKernel {
                name: kernel_name.to_string(),
            });
        }
        let state = self.state.lock().expect("state lock");
        let (manager, contents) = state.server.clone().ok_or_else(|| {
            ServerError::Adapter(
                "reference-router provisioner has no server wired (call set_server after compose)"
                    .to_string()
                    .into(),
            )
        })?;
        let router: Arc<dyn KernelRouter> = Arc::new(ServerKernelRouter::new(manager));
        Ok(Box::new(ReferenceRouterKernel::new(
            state.registry.clone(),
            router,
            Some(contents),
            state.default_db.clone(),
        )))
    }
}

/// Registers the `reference-router` spec on an md-router-kernel provisioner
/// (the launched kernels read the server handles from `provisioner`'s slot at
/// launch time — call `set_server` after `compose_in_process_server`).
pub fn register_on(
    router_provisioner: &MdRouterKernelProvisioner,
    provisioner: ReferenceRouterProvisioner,
) {
    router_provisioner.register_kernel(ReferenceRouterProvisioner::spec(), move || {
        let (manager, contents, registry, default_db) = {
            let state = provisioner.state.lock().expect("state lock");
            let (manager, contents) = state.server.clone().expect(
                "reference-router provisioner has no server wired (call set_server after compose)",
            );
            (
                manager,
                contents,
                state.registry.clone(),
                state.default_db.clone(),
            )
        };
        let router: Arc<dyn KernelRouter> = Arc::new(ServerKernelRouter::new(manager));
        Box::new(ReferenceRouterKernel::new(
            registry,
            router,
            Some(contents),
            default_db,
        ))
    });
}
