//! The default dyn-rt stack (ADR 0024): in-process `DefaultJupyterServer` with
//! the `dynrt` md-uri-router-kernel plus the `fn` and `key-router` specs
//! registered on it, wired with `wire_router`, plus a `DefaultJupyterClient`
//! over an `InProcessTransport` on that server. `StackBuilder` exposes every
//! piece as an override seam.
//!
//! Reflect values are not Send/Sync, so the shared handles are not either —
//! fine for the single-threaded in-process runtime (same as the kernels).
#![allow(clippy::arc_with_non_send_sync)]

use std::sync::Arc;

use dyn_rt_fn_kernel::adapters::kernel::register_on as register_fn_on;
use dyn_rt_fn_kernel::adapters::registry::DefaultFnRegistry;
use dyn_rt_fn_kernel::domain::ctx::FnContext;
use dyn_rt_fn_kernel::domain::kernel::FnRegistry;
use dyn_rt_jupyter_client::DefaultJupyterClient;
use dyn_rt_jupyter_client::adapters::client::inprocess::InProcessTransport;
use dyn_rt_jupyter_client::domain::client::Client;
use dyn_rt_jupyter_server::domain::server::Server;
use dyn_rt_key_router_kernel::adapters::kernel::{
    KeyRouterProvisioner, register_on as register_key_router_on, wire_router,
};
use dyn_rt_key_router_kernel::adapters::registry::DefaultLookupRegistry;
use dyn_rt_key_router_kernel::domain::processor::LookupRegistry;
use dyn_rt_manipulation_kernel::register_manipulation;
use dyn_rt_md_uri_router_kernel::adapters::kernel::{
    MdUriRouterKernelProvisioner, compose_in_process_server,
};

use crate::domain::Stack;

/// The full default stack: `compose_default_stack()`.
pub fn compose_default_stack() -> Stack {
    StackBuilder::new().build()
}

impl Default for Stack {
    fn default() -> Self {
        compose_default_stack()
    }
}

/// Builder for a [`Stack`] with every piece overridable. Defaults: a fresh
/// `MdUriRouterKernelProvisioner` with the `fn` and `key-router` specs registered
/// on it, an in-process server composed over it, and an in-process client on
/// that server.
pub struct StackBuilder {
    provisioner: Option<MdUriRouterKernelProvisioner>,
    fn_registry: Option<Arc<dyn FnRegistry>>,
    key_registry: Option<Arc<dyn LookupRegistry>>,
    server: Option<Arc<dyn Server>>,
    client: Option<Arc<dyn Client>>,
    session: String,
    username: String,
}

impl Default for StackBuilder {
    fn default() -> Self {
        Self::new()
    }
}

impl StackBuilder {
    pub fn new() -> Self {
        StackBuilder {
            provisioner: None,
            fn_registry: None,
            key_registry: None,
            server: None,
            client: None,
            session: "dyn-rt-stack".to_string(),
            username: "dyn-rt".to_string(),
        }
    }

    /// Take over the kernel set: register kernels on `provisioner` yourself
    /// (`dyn_rt_fn_kernel::adapters::kernel::register_on`,
    /// `dyn_rt_key_router_kernel::adapters::kernel::register_on`, or
    /// `MdUriRouterKernelProvisioner::register_kernel` for fully custom specs).
    /// With a custom provisioner the default `fn`/`key-router`
    /// registration is skipped — the provisioner you pass is served as-is.
    pub fn with_provisioner(mut self, provisioner: MdUriRouterKernelProvisioner) -> Self {
        self.provisioner = Some(provisioner);
        self
    }

    /// The fn registry shared by every launched fn-kernel (default: a fresh
    /// `DefaultFnRegistry`). Only seeds the default wiring — with
    /// [`Self::with_provisioner`], register the `fn` spec with this registry
    /// yourself. The handle is always exposed as [`Stack::fn_registry`].
    pub fn with_fn_registry(mut self, registry: Arc<dyn FnRegistry>) -> Self {
        self.fn_registry = Some(registry);
        self
    }

    /// The lookup registry shared by every launched key-router-kernel
    /// (default: a `DefaultLookupRegistry` with the built-in `hashmap` and
    /// `jsonpath` processors). Same rule as [`Self::with_fn_registry`]; the
    /// handle is always exposed as [`Stack::key_registry`].
    pub fn with_key_registry(mut self, registry: Arc<dyn LookupRegistry>) -> Self {
        self.key_registry = Some(registry);
        self
    }

    /// Use your own server — any `impl Server` behind `Arc`, e.g. a
    /// `DefaultJupyterServer::with_parts(..)` with a custom contents service
    /// or kernel manager. When no client is given, the default in-process
    /// client is built over THIS server.
    pub fn with_server(mut self, server: Arc<dyn Server>) -> Self {
        self.server = Some(server);
        self
    }

    /// Use your own client — any `impl Client` behind `Arc`, e.g. a
    /// `DefaultJupyterClient` over a custom `ClientTransport` (a wire
    /// adapter) or over a different server.
    pub fn with_client(mut self, client: Arc<dyn Client>) -> Self {
        self.client = Some(client);
        self
    }

    /// The envelope identity (session id / username) of the default client.
    pub fn with_identity(mut self, session: &str, username: &str) -> Self {
        self.session = session.to_string();
        self.username = username.to_string();
        self
    }

    pub fn build(self) -> Stack {
        let custom_provisioner = self.provisioner.is_some();
        let provisioner = self.provisioner.unwrap_or_default();
        let fn_registry: Arc<dyn FnRegistry> = self
            .fn_registry
            .unwrap_or_else(|| Arc::new(DefaultFnRegistry::new()));
        let key_registry: Arc<dyn LookupRegistry> = self
            .key_registry
            .unwrap_or_else(|| Arc::new(DefaultLookupRegistry::new()));

        // Default kernel registration — only on the default provisioner, so a
        // custom provisioner is served exactly as the caller configured it.
        let fn_context = FnContext::new();
        let key_provisioner = if custom_provisioner {
            None
        } else {
            register_fn_on(&provisioner, fn_registry.clone(), fn_context.clone());
            // the manipulation.* actions live in the shared fn registry — no
            // separate spec; cells invoke them via dynrt://fn-kernel/invoke
            register_manipulation(fn_registry.as_ref());
            let key_provisioner = KeyRouterProvisioner::new(key_registry.clone());
            register_key_router_on(&provisioner, &key_provisioner);
            Some(key_provisioner)
        };

        let server: Arc<dyn Server> = match self.server {
            Some(server) => server,
            None => {
                let server = compose_in_process_server(provisioner.clone());
                if let Some(key_provisioner) = &key_provisioner {
                    wire_router(&server.kernels, key_provisioner);
                }
                Arc::new(server)
            }
        };

        let client: Arc<dyn Client> = match self.client {
            Some(client) => client,
            None => Arc::new(DefaultJupyterClient::new(
                InProcessTransport::new(server.clone()),
                &self.session,
                &self.username,
            )),
        };

        Stack::from_parts(
            server,
            client,
            Some(provisioner),
            Some(fn_registry),
            if custom_provisioner {
                None
            } else {
                Some(fn_context)
            },
            Some(key_registry),
        )
    }
}
