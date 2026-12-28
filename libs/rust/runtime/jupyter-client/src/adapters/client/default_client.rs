//! jupyter-client application, client subdomain (ADR 0019/0024): the
//! high-level `DefaultJupyterClient` lives directly in this module. It implements the
//! composite [`Client`] port (a [`ClientTransport`] + identity) by delegating;
//! the high-level operations (`open_session` / `kernel_info` / `execute`) are
//! the port's default methods, kept here as thin inherent wrappers so existing
//! call sites don't change.

use async_trait::async_trait;
use dyn_rt_jupyter_protocol::domain::Message;
use dyn_rt_jupyter_server::domain::server::{
    Checkpoint, ContentModel, CreateSessionRequest, ExecutionContext, KernelChannelBus,
    KernelModel, KernelSpec, PatchSessionRequest, SessionModel,
};

use crate::domain::client::{Client, ClientTransport, ExecuteOutcome};
use crate::error::ClientError;

/// A general-purpose jupyter client over any [`ClientTransport`].
pub struct DefaultJupyterClient<T: ClientTransport> {
    transport: T,
    session: String,
    username: String,
}

impl<T: ClientTransport> DefaultJupyterClient<T> {
    pub fn new(transport: T, session: &str, username: &str) -> Self {
        DefaultJupyterClient {
            transport,
            session: session.to_string(),
            username: username.to_string(),
        }
    }

    // -- sessions / contents / kernels (REST-ish surface) --

    pub async fn open_session(
        &self,
        path: &str,
        kernel_name: Option<String>,
    ) -> Result<SessionModel, ClientError> {
        Client::open_session(self, path, kernel_name).await
    }

    pub async fn get_session(&self, id: &str) -> Result<SessionModel, ClientError> {
        self.transport.get_session(id).await
    }

    pub async fn update_session(
        &self,
        id: &str,
        patch: PatchSessionRequest,
    ) -> Result<SessionModel, ClientError> {
        self.transport.update_session(id, patch).await
    }

    pub async fn list_sessions(&self) -> Result<Vec<SessionModel>, ClientError> {
        self.transport.list_sessions().await
    }

    pub async fn close_session(&self, id: &str) -> Result<(), ClientError> {
        self.transport.delete_session(id).await
    }

    pub async fn get_contents(
        &self,
        path: &str,
        content: bool,
    ) -> Result<ContentModel, ClientError> {
        self.transport.get_contents(path, content).await
    }

    pub async fn save_contents(
        &self,
        path: &str,
        model: ContentModel,
    ) -> Result<ContentModel, ClientError> {
        self.transport.save_contents(path, model).await
    }

    pub async fn create_untitled(
        &self,
        path: &str,
        ext: Option<&str>,
        file_type: Option<&str>,
    ) -> Result<ContentModel, ClientError> {
        self.transport.create_untitled(path, ext, file_type).await
    }

    pub async fn checkpoint(&self, path: &str) -> Result<Checkpoint, ClientError> {
        self.transport.create_checkpoint(path).await
    }

    pub async fn kernel_specs(
        &self,
    ) -> Result<Vec<dyn_rt_jupyter_server::domain::server::KernelSpec>, ClientError> {
        self.transport.list_kernel_specs().await
    }

    pub async fn list_kernels(&self) -> Result<Vec<KernelModel>, ClientError> {
        self.transport.list_kernels().await
    }

    pub async fn interrupt(&self, kernel_id: &str) -> Result<(), ClientError> {
        self.transport.interrupt_kernel(kernel_id).await
    }

    pub async fn shutdown(&self, kernel_id: &str) -> Result<(), ClientError> {
        self.transport.shutdown_kernel(kernel_id).await
    }

    // -- wire messages --

    /// kernel_info_request → kernel_info_reply (direct dispatch, no channel).
    pub async fn kernel_info(&self, kernel_id: &str) -> Result<Message, ClientError> {
        Client::kernel_info(self, kernel_id).await
    }

    /// Executes one cell over a fresh channel connection: sends
    /// `execute_request`, dispatches the inbox, and collects the iopub
    /// broadcasts (busy … outputs … idle) plus the execute_reply.
    pub async fn execute(
        &self,
        kernel_id: &str,
        code: &str,
        cell_id: &str,
        session_id: &str,
    ) -> Result<ExecuteOutcome, ClientError> {
        Client::execute(self, kernel_id, code, cell_id, session_id).await
    }
}

/// `DefaultJupyterClient` IS a transport (delegating to its inner one), so it gets the
/// full composite [`Client`] port for free.
#[async_trait(?Send)]
impl<T: ClientTransport> ClientTransport for DefaultJupyterClient<T> {
    async fn create_session(&self, req: CreateSessionRequest) -> Result<SessionModel, ClientError> {
        self.transport.create_session(req).await
    }
    async fn get_session(&self, id: &str) -> Result<SessionModel, ClientError> {
        self.transport.get_session(id).await
    }
    async fn list_sessions(&self) -> Result<Vec<SessionModel>, ClientError> {
        self.transport.list_sessions().await
    }
    async fn update_session(
        &self,
        id: &str,
        patch: PatchSessionRequest,
    ) -> Result<SessionModel, ClientError> {
        self.transport.update_session(id, patch).await
    }
    async fn delete_session(&self, id: &str) -> Result<(), ClientError> {
        self.transport.delete_session(id).await
    }
    async fn get_contents(&self, path: &str, content: bool) -> Result<ContentModel, ClientError> {
        self.transport.get_contents(path, content).await
    }
    async fn save_contents(
        &self,
        path: &str,
        model: ContentModel,
    ) -> Result<ContentModel, ClientError> {
        self.transport.save_contents(path, model).await
    }
    async fn create_untitled(
        &self,
        path: &str,
        ext: Option<&str>,
        file_type: Option<&str>,
    ) -> Result<ContentModel, ClientError> {
        self.transport.create_untitled(path, ext, file_type).await
    }
    async fn rename_contents(
        &self,
        old_path: &str,
        new_path: &str,
    ) -> Result<ContentModel, ClientError> {
        self.transport.rename_contents(old_path, new_path).await
    }
    async fn delete_contents(&self, path: &str) -> Result<(), ClientError> {
        self.transport.delete_contents(path).await
    }
    async fn create_checkpoint(&self, path: &str) -> Result<Checkpoint, ClientError> {
        self.transport.create_checkpoint(path).await
    }
    async fn list_kernel_specs(&self) -> Result<Vec<KernelSpec>, ClientError> {
        self.transport.list_kernel_specs().await
    }
    async fn start_kernel(&self, name: &str) -> Result<KernelModel, ClientError> {
        self.transport.start_kernel(name).await
    }
    async fn list_kernels(&self) -> Result<Vec<KernelModel>, ClientError> {
        self.transport.list_kernels().await
    }
    async fn interrupt_kernel(&self, id: &str) -> Result<(), ClientError> {
        self.transport.interrupt_kernel(id).await
    }
    async fn shutdown_kernel(&self, id: &str) -> Result<(), ClientError> {
        self.transport.shutdown_kernel(id).await
    }
    async fn connect(&self, kernel_id: &str) -> Result<KernelChannelBus, ClientError> {
        self.transport.connect(kernel_id).await
    }
    async fn send(&self, kernel_id: &str, msg: Message) -> Result<(), ClientError> {
        self.transport.send(kernel_id, msg).await
    }
    async fn dispatch(
        &self,
        kernel_id: &str,
        msg: Message,
        ctx: &ExecutionContext,
    ) -> Result<Option<Message>, ClientError> {
        self.transport.dispatch(kernel_id, msg, ctx).await
    }
    async fn dispatch_pending(
        &self,
        kernel_id: &str,
        ctx: &ExecutionContext,
    ) -> Result<Option<Message>, ClientError> {
        self.transport.dispatch_pending(kernel_id, ctx).await
    }
}

impl<T: ClientTransport> Client for DefaultJupyterClient<T> {
    fn session(&self) -> &str {
        &self.session
    }

    fn username(&self) -> &str {
        &self.username
    }
}
