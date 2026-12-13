//! dyn-rt-stack domain: the composed runtime as a set of port handles.

//! The `Stack`: what it means to be a composed dyn-rt runtime — one jupyter
//! server + one jupyter client + the kernel provisioner and kernel registries,
//! every piece behind `Arc` so any of them can be swapped at initialization
//! (ADR 0024).

use std::sync::Arc;

use dyn_rt_fn_kernel::domain::ctx::FnContext;
use dyn_rt_fn_kernel::domain::kernel::FnRegistry;
use dyn_rt_jupyter_client::domain::client::Client;
use dyn_rt_jupyter_server::domain::server::Server;
use dyn_rt_key_router_kernel::domain::processor::LookupRegistry;
use dyn_rt_md_uri_router_kernel::adapters::kernel::MdUriRouterKernelProvisioner;

/// A composed dyn-rt runtime. Built by
/// [`crate::application::compose_default_stack`] (full defaults) or
/// [`crate::application::StackBuilder`] (override any piece); the parts
/// are ports behind `Arc`, so holding a `Stack` is enough to drive the whole
/// runtime from a program.
pub struct Stack {
    server: Arc<dyn Server>,
    client: Arc<dyn Client>,
    router_provisioner: Option<MdUriRouterKernelProvisioner>,
    fn_registry: Option<Arc<dyn FnRegistry>>,
    fn_context: Option<FnContext>,
    key_registry: Option<Arc<dyn LookupRegistry>>,
}

impl Stack {
    pub(crate) fn from_parts(
        server: Arc<dyn Server>,
        client: Arc<dyn Client>,
        router_provisioner: Option<MdUriRouterKernelProvisioner>,
        fn_registry: Option<Arc<dyn FnRegistry>>,
        fn_context: Option<FnContext>,
        key_registry: Option<Arc<dyn LookupRegistry>>,
    ) -> Self {
        Stack {
            server,
            client,
            router_provisioner,
            fn_registry,
            fn_context,
            key_registry,
        }
    }

    /// The jupyter server (any `impl Server` behind `Arc` — the in-process
    /// `DefaultJupyterServer` by default).
    pub fn server(&self) -> Arc<dyn Server> {
        self.server.clone()
    }

    /// The jupyter client (any `impl Client` behind `Arc` — a
    /// `DefaultJupyterClient` over an `InProcessTransport` by default).
    pub fn client(&self) -> Arc<dyn Client> {
        self.client.clone()
    }

    /// The router provisioner the server was built from, when the default
    /// wiring was used — register further kernel specs on it
    /// (`register_kernel`) and they are launchable/routable immediately.
    pub fn router_provisioner(&self) -> Option<&MdUriRouterKernelProvisioner> {
        self.router_provisioner.as_ref()
    }

    /// The fn registry shared by every launched fn-kernel — register
    /// functions here (`dyn_rt_fn_kernel::domain::kernel::register_fn`).
    pub fn fn_registry(&self) -> Option<Arc<dyn FnRegistry>> {
        self.fn_registry.clone()
    }

    /// The session `FnContext` shared by every launched fn-kernel (present when
    /// the default wiring was used) — set ctx values in-program here; kernels
    /// see them (e.g. a validator/converter source stored under a key).
    pub fn fn_context(&self) -> Option<FnContext> {
        self.fn_context.clone()
    }

    /// The lookup registry shared by every launched key-router-kernel —
    /// register lookups/processors here.
    pub fn key_registry(&self) -> Option<Arc<dyn LookupRegistry>> {
        self.key_registry.clone()
    }
}
