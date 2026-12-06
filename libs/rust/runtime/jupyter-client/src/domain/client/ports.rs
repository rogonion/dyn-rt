//! jupyter-client domain, client side: the transport port — how the client
//! reaches a jupyter server. The in-process adapter drives `dyn-rt-jupyter-server`
//! directly; a wire (WS/REST/ZMQ) adapter later implements the same port.

use dyn_rt_jupyter_protocol::domain::Message;
use dyn_rt_jupyter_server::domain::server::{
    Checkpoint, ContentModel, CreateSessionRequest, ExecutionContext, KernelChannelBus,
    KernelModel, KernelSpec, PatchSessionRequest, SessionModel,
};

use crate::error::ClientError;

/// PORT: the server access a client talks to. Mirrors the jupyter server
/// surface: REST-ish operations (sessions, contents, kernels) plus the
/// channel connection for wire messages.
pub trait ClientTransport {
    // -- sessions (POST/GET/DELETE /api/sessions) --
    fn create_session(&self, req: CreateSessionRequest) -> Result<SessionModel, ClientError>;
    fn get_session(&self, id: &str) -> Result<SessionModel, ClientError>;
    fn list_sessions(&self) -> Result<Vec<SessionModel>, ClientError>;
    fn update_session(
        &self,
        id: &str,
        patch: PatchSessionRequest,
    ) -> Result<SessionModel, ClientError>;
    fn delete_session(&self, id: &str) -> Result<(), ClientError>;

    // -- contents (GET/PUT/POST/DELETE /api/contents/{path}) --
    fn get_contents(&self, path: &str, content: bool) -> Result<ContentModel, ClientError>;
    fn save_contents(&self, path: &str, model: ContentModel) -> Result<ContentModel, ClientError>;
    fn create_untitled(
        &self,
        path: &str,
        ext: Option<&str>,
        file_type: Option<&str>,
    ) -> Result<ContentModel, ClientError>;
    fn rename_contents(&self, old_path: &str, new_path: &str) -> Result<ContentModel, ClientError>;
    fn delete_contents(&self, path: &str) -> Result<(), ClientError>;
    fn create_checkpoint(&self, path: &str) -> Result<Checkpoint, ClientError>;

    // -- kernels (GET/POST/DELETE /api/kernels, /api/kernelspecs) --
    fn list_kernel_specs(&self) -> Result<Vec<KernelSpec>, ClientError>;
    fn start_kernel(&self, name: &str) -> Result<KernelModel, ClientError>;
    fn list_kernels(&self) -> Result<Vec<KernelModel>, ClientError>;
    fn interrupt_kernel(&self, id: &str) -> Result<(), ClientError>;
    fn shutdown_kernel(&self, id: &str) -> Result<(), ClientError>;

    // -- channels (WS /api/kernels/{id}/channels) --
    fn connect(&self, kernel_id: &str) -> Result<KernelChannelBus, ClientError>;
    /// Sends one message into the kernel's request inbox (the client->kernel
    /// channel end).
    fn send(&self, kernel_id: &str, msg: Message) -> Result<(), ClientError>;
    /// Dispatches one message directly (no inbox), returning the shell/control
    /// reply if any. Broadcasts flow to the channel listeners from `connect`.
    fn dispatch(
        &self,
        kernel_id: &str,
        msg: Message,
        ctx: &ExecutionContext,
    ) -> Result<Option<Message>, ClientError>;
    /// Dispatches all pending inbox messages, returning the last reply.
    fn dispatch_pending(
        &self,
        kernel_id: &str,
        ctx: &ExecutionContext,
    ) -> Result<Option<Message>, ClientError>;
}
