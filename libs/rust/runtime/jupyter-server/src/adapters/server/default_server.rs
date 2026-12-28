//! The composed in-process jupyter server (ADR 0019): contents store, kernel
//! manager, and session manager wired together, std-only. A ZMQ/WS adapter
//! later exposes the same operations over the wire without touching the domain.
//!
//! Single-threaded by design: reflected values are `Box<dyn Reflect>`, which is
//! not `Send`, so the shared stores use `Arc<Mutex<..>>` within one thread.
//!
//! Generic over the contents service `C` and kernel manager `K` (ADR 0024): the
//! default type parameters keep `DefaultJupyterServer` meaning the all-default
//! composition, while `with_parts` swaps any sub-port (e.g. a disk-backed
//! contents service) without reimplementing the server.

use async_trait::async_trait;
use dyn_rt_jupyter_protocol::domain::Message;

use crate::adapters::server::{
    DefaultKernelManager, DefaultSessionManager, InMemoryContentsService,
};
use crate::domain::server::{
    Checkpoint, ContentModel, ContentsService, CreateSessionRequest, ExecutionContext,
    KernelBackend, KernelChannelBus, KernelManager, KernelModel, KernelProvisioner, KernelReply,
    KernelSpec, PatchSessionRequest, Server, SessionManager, SessionModel,
};
use crate::error::ServerError;
use dyn_rt_reflect::EntityMap;

/// The composed default server. Create with a provisioner (which knows the
/// available kernels — e.g. one that launches the md-uri-router-kernel for
/// `dynrt`), or with [`Self::with_parts`] to also override the contents
/// service and/or kernel manager.
pub struct DefaultJupyterServer<
    C: ContentsService + Clone = InMemoryContentsService,
    K: KernelManager + Clone = DefaultKernelManager,
> {
    pub contents: C,
    pub kernels: K,
    pub sessions: DefaultSessionManager<C, K>,
}

impl DefaultJupyterServer<InMemoryContentsService, DefaultKernelManager> {
    pub fn new(provisioner: Box<dyn KernelProvisioner>) -> Self {
        Self::with_parts(
            InMemoryContentsService::new(),
            DefaultKernelManager::new(provisioner),
        )
    }
}

impl<C: ContentsService + Clone, K: KernelManager + Clone> DefaultJupyterServer<C, K> {
    /// Compose the server from its sub-ports: the session manager is wired over
    /// the given contents service and kernel manager.
    pub fn with_parts(contents: C, kernels: K) -> Self {
        let sessions = DefaultSessionManager::new(contents.clone(), kernels.clone());
        DefaultJupyterServer {
            contents,
            kernels,
            sessions,
        }
    }

    /// Handles one client message for a kernel: dispatches to the backend with
    /// busy/idle wrapping, broadcasts iopub messages to channel listeners, and
    /// returns the shell/control reply.
    pub async fn handle_message(
        &self,
        kernel_id: &str,
        msg: Message,
        ctx: &ExecutionContext,
    ) -> Result<KernelReply, ServerError> {
        Server::handle(self, kernel_id, msg, ctx).await
    }

    /// Connects a client channel to a kernel (WS /api/kernels/{id}/channels).
    pub async fn connect(&self, kernel_id: &str) -> Result<KernelChannelBus, ServerError> {
        Server::connect(self, kernel_id).await
    }
}

// The five role ports, delegated to the composed parts — so `DefaultJupyterServer`
// is a full `Server` (ADR 0024 composite port), whatever `C`/`K` are.

#[async_trait(?Send)]
impl<C: ContentsService + Clone, K: KernelManager + Clone> KernelProvisioner
    for DefaultJupyterServer<C, K>
{
    fn list_specs(&self) -> Result<Vec<KernelSpec>, ServerError> {
        self.kernels.provisioner().list_specs()
    }

    async fn launch(
        &self,
        kernel_name: &str,
        notebook_metadata: Option<EntityMap>,
    ) -> Result<Box<dyn KernelBackend>, ServerError> {
        self.kernels
            .provisioner()
            .launch(kernel_name, notebook_metadata)
            .await
    }
}

#[async_trait(?Send)]
impl<C: ContentsService + Clone, K: KernelManager + Clone> KernelManager
    for DefaultJupyterServer<C, K>
{
    async fn start_kernel(
        &self,
        name: &str,
        notebook_metadata: Option<EntityMap>,
    ) -> Result<KernelModel, ServerError> {
        self.kernels.start_kernel(name, notebook_metadata).await
    }

    async fn get_kernel(&self, id: &str) -> Result<KernelModel, ServerError> {
        self.kernels.get_kernel(id).await
    }

    async fn list_kernels(&self) -> Result<Vec<KernelModel>, ServerError> {
        self.kernels.list_kernels().await
    }

    async fn interrupt_kernel(&self, id: &str) -> Result<(), ServerError> {
        self.kernels.interrupt_kernel(id).await
    }

    async fn restart_kernel(&self, id: &str) -> Result<(), ServerError> {
        self.kernels.restart_kernel(id).await
    }

    async fn shutdown_kernel(&self, id: &str) -> Result<(), ServerError> {
        self.kernels.shutdown_kernel(id).await
    }

    async fn connect_channels(&self, id: &str) -> Result<KernelChannelBus, ServerError> {
        self.kernels.connect_channels(id).await
    }

    async fn dispatch(
        &self,
        kernel_id: &str,
        msg: Message,
        ctx: &ExecutionContext,
    ) -> Result<KernelReply, ServerError> {
        self.kernels.dispatch(kernel_id, msg, ctx).await
    }

    fn provisioner(&self) -> &dyn KernelProvisioner {
        self.kernels.provisioner()
    }

    async fn send_request(&self, kernel_id: &str, msg: Message) -> Result<(), ServerError> {
        self.kernels.send_request(kernel_id, msg).await
    }

    async fn poll_inbox(&self, kernel_id: &str) -> Result<Vec<Message>, ServerError> {
        self.kernels.poll_inbox(kernel_id).await
    }
}

#[async_trait(?Send)]
impl<C: ContentsService + Clone, K: KernelManager + Clone> SessionManager
    for DefaultJupyterServer<C, K>
{
    async fn create_or_get(&self, req: CreateSessionRequest) -> Result<SessionModel, ServerError> {
        self.sessions.create_or_get(req).await
    }

    async fn get(&self, id: &str) -> Result<SessionModel, ServerError> {
        self.sessions.get(id).await
    }

    async fn list(&self) -> Result<Vec<SessionModel>, ServerError> {
        self.sessions.list().await
    }

    async fn update(
        &self,
        id: &str,
        patch: PatchSessionRequest,
    ) -> Result<SessionModel, ServerError> {
        self.sessions.update(id, patch).await
    }

    async fn delete(&self, id: &str) -> Result<(), ServerError> {
        self.sessions.delete(id).await
    }
}

#[async_trait(?Send)]
impl<C: ContentsService + Clone, K: KernelManager + Clone> ContentsService
    for DefaultJupyterServer<C, K>
{
    async fn get(&self, path: &str, content: bool) -> Result<ContentModel, ServerError> {
        self.contents.get(path, content).await
    }

    async fn save(&self, path: &str, model: ContentModel) -> Result<ContentModel, ServerError> {
        self.contents.save(path, model).await
    }

    async fn create_untitled(
        &self,
        path: &str,
        ext: Option<&str>,
        file_type: Option<&str>,
    ) -> Result<ContentModel, ServerError> {
        self.contents.create_untitled(path, ext, file_type).await
    }

    async fn rename(&self, old_path: &str, new_path: &str) -> Result<ContentModel, ServerError> {
        self.contents.rename(old_path, new_path).await
    }

    async fn delete(&self, path: &str) -> Result<(), ServerError> {
        self.contents.delete(path).await
    }

    async fn create_checkpoint(&self, path: &str) -> Result<Checkpoint, ServerError> {
        self.contents.create_checkpoint(path).await
    }

    async fn restore_checkpoint(&self, path: &str, checkpoint_id: &str) -> Result<(), ServerError> {
        self.contents.restore_checkpoint(path, checkpoint_id).await
    }
}

impl<C: ContentsService + Clone, K: KernelManager + Clone> Server for DefaultJupyterServer<C, K> {}
