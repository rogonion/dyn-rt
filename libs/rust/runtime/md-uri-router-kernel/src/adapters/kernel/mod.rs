// Reflect values are not Send/Sync, so the router Arc is not either — fine for the
// single-threaded in-process server (same as DefaultKernelManager).
#![allow(clippy::arc_with_non_send_sync)]

//! The md-uri-router-kernel kernel adapters for the jupyter-server
//! (ADR 0024: the DEFAULT implementations of the domain ports):
//!
//! - `default.rs` — [`DefaultMdUriRouterKernel`], the default
//!   [`UriRouterKernel`] adapter (a pure proxy [`KernelBackend`]).
//! - `pattern_registry.rs` — [`PatternUriKernelRegistry`], the default
//!   [`UriKernelRegistry`] (uri-matcher patterns + format tokens).
//! - [`ServerKernelRouter`] — the [`KernelRouter`] port over the server's
//!   `DefaultKernelManager`: downstream kernels are ordinary server kernels
//!   (start-or-get by spec name, then the normal dispatch path).
//! - [`MdUriRouterKernelProvisioner`] — launches `DefaultMdUriRouterKernel`
//!   proxies for the `dynrt` spec and delegates any other registered spec
//!   (fn, …) to its factory. It owns the shared [`UriKernelRegistry`]:
//!   `register_kernel` seeds it from the spec's `uri_patterns` / `formats`
//!   metadata, and callers can also register entries directly via
//!   [`MdUriRouterKernelProvisioner::registry`].
//! - [`compose_local_server`] — wires the two together (the provisioner
//!   needs the manager as its router; the manager needs the provisioner).

pub mod default;
pub mod pattern_registry;

pub use default::*;
pub use pattern_registry::*;

use std::sync::{Arc, Mutex};

use async_trait::async_trait;

use dyn_rt_jupyter_protocol::domain::Message;
use dyn_rt_jupyter_server::adapters::server::DefaultKernelManager;
use dyn_rt_jupyter_server::adapters::server::default_server::DefaultJupyterServer;
use dyn_rt_jupyter_server::domain::server::{
    ExecutionContext, KernelBackend, KernelManager, KernelProvisioner, KernelReply, KernelSpec,
};
use dyn_rt_jupyter_server::error::ServerError;
use dyn_rt_reflect::{EntityMap, as_sequence, entity_map};

use crate::domain::kernel::{KERNEL_SPEC_NAME, KernelRouter, STAMP_URI, UriKernelRegistry};
use crate::error::MdUriRouterKernelError;

/// A factory producing one fresh kernel backend per launch.
pub type BackendFactory = Box<dyn Fn() -> Box<dyn KernelBackend>>;

/// The [`KernelRouter`] port over any jupyter-server `KernelManager` (the
/// `DefaultKernelManager` by default): routes by spec name through the port's
/// `dispatch_by_name`, so a custom kernel manager works unchanged.
pub struct ServerKernelRouter<M: KernelManager = DefaultKernelManager> {
    manager: M,
}

impl<M: KernelManager> ServerKernelRouter<M> {
    pub fn new(manager: M) -> Self {
        ServerKernelRouter { manager }
    }
}

#[async_trait(?Send)]
impl<M: KernelManager + 'static> KernelRouter for ServerKernelRouter<M> {
    async fn route(
        &self,
        kernel_name: &str,
        message: Message,
        ctx: &ExecutionContext,
    ) -> Result<KernelReply, ServerError> {
        self.manager
            .dispatch_by_name(kernel_name, message, ctx)
            .await
    }
}

/// Reads a string array from a kernelspec metadata map, empty when absent.
fn spec_meta_strings(metadata: &EntityMap, key: &str) -> Vec<String> {
    metadata
        .get(key)
        .and_then(as_sequence)
        .map(|seq| {
            seq.reflect_iter()
                .filter_map(|item| item.reflect_scalar_string())
                .collect()
        })
        .unwrap_or_default()
}

/// Shared provisioner state (the provisioner is cloned into the server and
/// kept by the caller to wire the router afterwards).
struct ProvisionerState {
    spec_name: String,
    router: Option<Arc<dyn KernelRouter>>,
    registry: Arc<dyn UriKernelRegistry>,
    extras: Vec<(KernelSpec, BackendFactory)>,
}

/// Launches md-uri-router-kernel proxies under the `dynrt` spec; other
/// registered specs (fn, …) launch through their factories and are
/// directly addressable by the server as normal kernels.
#[derive(Clone)]
pub struct MdUriRouterKernelProvisioner {
    state: Arc<Mutex<ProvisionerState>>,
}

impl Default for MdUriRouterKernelProvisioner {
    fn default() -> Self {
        Self::new()
    }
}

impl MdUriRouterKernelProvisioner {
    pub fn new() -> Self {
        MdUriRouterKernelProvisioner {
            state: Arc::new(Mutex::new(ProvisionerState {
                spec_name: KERNEL_SPEC_NAME.to_string(),
                router: None,
                registry: Arc::new(PatternUriKernelRegistry::new()),
                extras: Vec::new(),
            })),
        }
    }

    /// The shared uri kernel registry the router kernels use (register entries
    /// directly, or seed them via [`Self::register_kernel`]'s spec metadata).
    pub fn registry(&self) -> Arc<dyn UriKernelRegistry> {
        self.state.lock().expect("state lock").registry.clone()
    }

    /// Wires the server-side router the md-uri-router-kernel proxies into (call
    /// after the server is built — see [`compose_local_server`]).
    pub fn set_router(&self, router: Arc<dyn KernelRouter>) {
        self.state.lock().expect("state lock").router = Some(router);
    }

    /// Registers another kernelspec (e.g. `fn`) with a factory — the server
    /// can then launch it directly AND the router can route to it. The spec's
    /// `uri_patterns` / `formats` metadata seed the shared registry.
    pub fn register_kernel(
        &self,
        spec: KernelSpec,
        factory: impl Fn() -> Box<dyn KernelBackend> + 'static,
    ) -> Result<(), MdUriRouterKernelError> {
        let patterns = spec_meta_strings(&spec.metadata, "uri_patterns");
        let formats = spec_meta_strings(&spec.metadata, "formats");
        if !patterns.is_empty() || !formats.is_empty() {
            let pattern_refs: Vec<&str> = patterns.iter().map(String::as_str).collect();
            let format_refs: Vec<&str> = formats.iter().map(String::as_str).collect();
            self.registry()
                .register(&pattern_refs, &format_refs, &spec.name)?;
        }
        self.state
            .lock()
            .expect("state lock")
            .extras
            .push((spec, Box::new(factory)));
        Ok(())
    }
}

#[async_trait(?Send)]
impl KernelProvisioner for MdUriRouterKernelProvisioner {
    fn list_specs(&self) -> Result<Vec<KernelSpec>, ServerError> {
        let state = self.state.lock().expect("state lock");
        let mut specs = vec![KernelSpec {
            name: state.spec_name.clone(),
            display_name: "dyn-rt (markdown URI router kernel)".to_string(),
            language: "markdown".to_string(),
            metadata: entity_map! {
                "stamp_uri" => STAMP_URI.to_string(),
            },
        }];
        specs.extend(state.extras.iter().map(|(spec, _)| spec.clone()));
        Ok(specs)
    }

    async fn launch(
        &self,
        kernel_name: &str,
        _notebook_metadata: Option<EntityMap>,
    ) -> Result<Box<dyn KernelBackend>, ServerError> {
        let state = self.state.lock().expect("state lock");
        if kernel_name == state.spec_name {
            let router = state.router.clone().ok_or_else(|| {
                ServerError::Adapter(
                    "md-uri-router-kernel provisioner has no router wired (use compose_local_server)"
                        .to_string()
                        .into(),
                )
            })?;
            return Ok(Box::new(DefaultMdUriRouterKernel::new(
                router,
                state.registry.clone(),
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

/// Builds an [`DefaultJupyterServer`] whose provisioner serves the `dynrt`
/// md-uri-router-kernel proxy plus any specs registered on `provisioner`, with
/// the router wired.
pub fn compose_local_server(provisioner: MdUriRouterKernelProvisioner) -> DefaultJupyterServer {
    let server = DefaultJupyterServer::new(Box::new(provisioner.clone()));
    provisioner.set_router(Arc::new(ServerKernelRouter::new(server.kernels.clone())));
    server
}
