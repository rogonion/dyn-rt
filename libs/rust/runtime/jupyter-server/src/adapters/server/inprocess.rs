//! The composed in-process jupyter server (ADR 0019): contents store, kernel
//! manager, and session manager wired together, std-only. A ZMQ/WS adapter
//! later exposes the same operations over the wire without touching the domain.
//!
//! Single-threaded by design: reflected values are `Box<dyn Reflect>`, which is
//! not `Send`, so the shared stores use `Arc<Mutex<..>>` within one thread.

use dyn_rt_jupyter_protocol::domain::Message;

use crate::application::server::{
    DefaultKernelManager, DefaultSessionManager, InMemoryContentsService,
};
use crate::domain::server::{
    ExecutionContext, KernelChannelBus, KernelManager, KernelProvisioner, KernelReply,
};
use crate::error::ServerError;

/// The composed default server. Create with a provisioner (which knows the
/// available kernels — e.g. one that launches the md-router-kernel for `dynrt`).
pub struct InProcessServer {
    pub contents: InMemoryContentsService,
    pub kernels: DefaultKernelManager,
    pub sessions: DefaultSessionManager<InMemoryContentsService, DefaultKernelManager>,
}

impl InProcessServer {
    pub fn new(provisioner: Box<dyn KernelProvisioner>) -> Self {
        let contents = InMemoryContentsService::new();
        let kernels = DefaultKernelManager::new(provisioner);
        let sessions = DefaultSessionManager::new(contents.clone(), kernels.clone());
        InProcessServer {
            contents,
            kernels,
            sessions,
        }
    }

    /// Handles one client message for a kernel: dispatches to the backend with
    /// busy/idle wrapping, broadcasts iopub messages to channel listeners, and
    /// returns the shell/control reply.
    pub fn handle_message(
        &self,
        kernel_id: &str,
        msg: Message,
        ctx: &ExecutionContext,
    ) -> Result<KernelReply, ServerError> {
        self.kernels.dispatch(kernel_id, msg, ctx)
    }

    /// Connects a client channel to a kernel (WS /api/kernels/{id}/channels).
    pub fn connect(&self, kernel_id: &str) -> Result<KernelChannelBus, ServerError> {
        self.kernels.connect_channels(kernel_id)
    }
}
