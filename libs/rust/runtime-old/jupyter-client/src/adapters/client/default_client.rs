//! jupyter-client application, client subdomain (ADR 0019/0024): the
//! high-level `DefaultJupyterClient` lives directly in this module. It implements the
//! composite [`Client`] port (a [`ClientTransport`] + identity) by delegating;
//! the high-level operations (`open_session` / `kernel_info` / `execute`) are
//! the port's default methods, kept here as thin inherent wrappers so existing
//! call sites don't change.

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

    pub fn open_session(
        &self,
        path: &str,
        kernel_name: Option<String>,
    ) -> Result<SessionModel, ClientError> {
        Client::open_session(self, path, kernel_name)
    }

    pub fn get_session(&self, id: &str) -> Result<SessionModel, ClientError> {
        self.transport.get_session(id)
    }

    pub fn update_session(
        &self,
        id: &str,
        patch: PatchSessionRequest,
    ) -> Result<SessionModel, ClientError> {
        self.transport.update_session(id, patch)
    }

    pub fn list_sessions(&self) -> Result<Vec<SessionModel>, ClientError> {
        self.transport.list_sessions()
    }

    pub fn close_session(&self, id: &str) -> Result<(), ClientError> {
        self.transport.delete_session(id)
    }

    pub fn get_contents(&self, path: &str, content: bool) -> Result<ContentModel, ClientError> {
        self.transport.get_contents(path, content)
    }

    pub fn save_contents(
        &self,
        path: &str,
        model: ContentModel,
    ) -> Result<ContentModel, ClientError> {
        self.transport.save_contents(path, model)
    }

    pub fn create_untitled(
        &self,
        path: &str,
        ext: Option<&str>,
        file_type: Option<&str>,
    ) -> Result<ContentModel, ClientError> {
        self.transport.create_untitled(path, ext, file_type)
    }

    pub fn checkpoint(&self, path: &str) -> Result<Checkpoint, ClientError> {
        self.transport.create_checkpoint(path)
    }

    pub fn kernel_specs(
        &self,
    ) -> Result<Vec<dyn_rt_jupyter_server::domain::server::KernelSpec>, ClientError> {
        self.transport.list_kernel_specs()
    }

    pub fn list_kernels(&self) -> Result<Vec<KernelModel>, ClientError> {
        self.transport.list_kernels()
    }

    pub fn interrupt(&self, kernel_id: &str) -> Result<(), ClientError> {
        self.transport.interrupt_kernel(kernel_id)
    }

    pub fn shutdown(&self, kernel_id: &str) -> Result<(), ClientError> {
        self.transport.shutdown_kernel(kernel_id)
    }

    // -- wire messages --

    /// kernel_info_request → kernel_info_reply (direct dispatch, no channel).
    pub fn kernel_info(&self, kernel_id: &str) -> Result<Message, ClientError> {
        Client::kernel_info(self, kernel_id)
    }

    /// Executes one cell over a fresh channel connection: sends
    /// `execute_request`, dispatches the inbox, and collects the iopub
    /// broadcasts (busy … outputs … idle) plus the execute_reply.
    pub fn execute(
        &self,
        kernel_id: &str,
        code: &str,
        cell_id: &str,
        session_id: &str,
    ) -> Result<ExecuteOutcome, ClientError> {
        Client::execute(self, kernel_id, code, cell_id, session_id)
    }
}

/// `DefaultJupyterClient` IS a transport (delegating to its inner one), so it gets the
/// full composite [`Client`] port for free.
impl<T: ClientTransport> ClientTransport for DefaultJupyterClient<T> {
    fn create_session(&self, req: CreateSessionRequest) -> Result<SessionModel, ClientError> {
        self.transport.create_session(req)
    }
    fn get_session(&self, id: &str) -> Result<SessionModel, ClientError> {
        self.transport.get_session(id)
    }
    fn list_sessions(&self) -> Result<Vec<SessionModel>, ClientError> {
        self.transport.list_sessions()
    }
    fn update_session(
        &self,
        id: &str,
        patch: PatchSessionRequest,
    ) -> Result<SessionModel, ClientError> {
        self.transport.update_session(id, patch)
    }
    fn delete_session(&self, id: &str) -> Result<(), ClientError> {
        self.transport.delete_session(id)
    }
    fn get_contents(&self, path: &str, content: bool) -> Result<ContentModel, ClientError> {
        self.transport.get_contents(path, content)
    }
    fn save_contents(&self, path: &str, model: ContentModel) -> Result<ContentModel, ClientError> {
        self.transport.save_contents(path, model)
    }
    fn create_untitled(
        &self,
        path: &str,
        ext: Option<&str>,
        file_type: Option<&str>,
    ) -> Result<ContentModel, ClientError> {
        self.transport.create_untitled(path, ext, file_type)
    }
    fn rename_contents(&self, old_path: &str, new_path: &str) -> Result<ContentModel, ClientError> {
        self.transport.rename_contents(old_path, new_path)
    }
    fn delete_contents(&self, path: &str) -> Result<(), ClientError> {
        self.transport.delete_contents(path)
    }
    fn create_checkpoint(&self, path: &str) -> Result<Checkpoint, ClientError> {
        self.transport.create_checkpoint(path)
    }
    fn list_kernel_specs(&self) -> Result<Vec<KernelSpec>, ClientError> {
        self.transport.list_kernel_specs()
    }
    fn start_kernel(&self, name: &str) -> Result<KernelModel, ClientError> {
        self.transport.start_kernel(name)
    }
    fn list_kernels(&self) -> Result<Vec<KernelModel>, ClientError> {
        self.transport.list_kernels()
    }
    fn interrupt_kernel(&self, id: &str) -> Result<(), ClientError> {
        self.transport.interrupt_kernel(id)
    }
    fn shutdown_kernel(&self, id: &str) -> Result<(), ClientError> {
        self.transport.shutdown_kernel(id)
    }
    fn connect(&self, kernel_id: &str) -> Result<KernelChannelBus, ClientError> {
        self.transport.connect(kernel_id)
    }
    fn send(&self, kernel_id: &str, msg: Message) -> Result<(), ClientError> {
        self.transport.send(kernel_id, msg)
    }
    fn dispatch(
        &self,
        kernel_id: &str,
        msg: Message,
        ctx: &ExecutionContext,
    ) -> Result<Option<Message>, ClientError> {
        self.transport.dispatch(kernel_id, msg, ctx)
    }
    fn dispatch_pending(
        &self,
        kernel_id: &str,
        ctx: &ExecutionContext,
    ) -> Result<Option<Message>, ClientError> {
        self.transport.dispatch_pending(kernel_id, ctx)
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
