//! In-process client transport (ADR 0019): drives a `dyn-rt-jupyter-server`
//! `DefaultJupyterServer` directly. A wire adapter (WS/REST/ZMQ) implements the same
//! `ClientTransport` port later.

use dyn_rt_jupyter_protocol::domain::Message;
use dyn_rt_jupyter_server::adapters::server::default_server::DefaultJupyterServer;
use dyn_rt_jupyter_server::domain::server::{
    Checkpoint, ContentModel, ContentsService, CreateSessionRequest, ExecutionContext,
    KernelChannelBus, KernelManager, KernelModel, KernelSpec, PatchSessionRequest, SessionManager,
    SessionModel,
};

use crate::domain::client::ClientTransport;
use crate::error::ClientError;

/// Client transport over an in-process server.
pub struct InProcessTransport {
    server: DefaultJupyterServer,
}

impl InProcessTransport {
    pub fn new(server: DefaultJupyterServer) -> Self {
        InProcessTransport { server }
    }

    pub fn server(&self) -> &DefaultJupyterServer {
        &self.server
    }
}

impl ClientTransport for InProcessTransport {
    fn create_session(&self, req: CreateSessionRequest) -> Result<SessionModel, ClientError> {
        Ok(self.server.sessions.create_or_get(req)?)
    }

    fn get_session(&self, id: &str) -> Result<SessionModel, ClientError> {
        Ok(self.server.sessions.get(id)?)
    }

    fn list_sessions(&self) -> Result<Vec<SessionModel>, ClientError> {
        Ok(self.server.sessions.list()?)
    }

    fn update_session(
        &self,
        id: &str,
        patch: PatchSessionRequest,
    ) -> Result<SessionModel, ClientError> {
        Ok(self.server.sessions.update(id, patch)?)
    }

    fn delete_session(&self, id: &str) -> Result<(), ClientError> {
        Ok(self.server.sessions.delete(id)?)
    }

    fn get_contents(&self, path: &str, content: bool) -> Result<ContentModel, ClientError> {
        Ok(self.server.contents.get(path, content)?)
    }

    fn save_contents(&self, path: &str, model: ContentModel) -> Result<ContentModel, ClientError> {
        Ok(self.server.contents.save(path, model)?)
    }

    fn create_untitled(
        &self,
        path: &str,
        ext: Option<&str>,
        file_type: Option<&str>,
    ) -> Result<ContentModel, ClientError> {
        Ok(self.server.contents.create_untitled(path, ext, file_type)?)
    }

    fn rename_contents(&self, old_path: &str, new_path: &str) -> Result<ContentModel, ClientError> {
        Ok(self.server.contents.rename(old_path, new_path)?)
    }

    fn delete_contents(&self, path: &str) -> Result<(), ClientError> {
        Ok(self.server.contents.delete(path)?)
    }

    fn create_checkpoint(&self, path: &str) -> Result<Checkpoint, ClientError> {
        Ok(self.server.contents.create_checkpoint(path)?)
    }

    fn list_kernel_specs(&self) -> Result<Vec<KernelSpec>, ClientError> {
        Ok(self.server.kernels.provisioner().list_specs()?)
    }

    fn start_kernel(&self, name: &str) -> Result<KernelModel, ClientError> {
        Ok(self.server.kernels.start_kernel(name, None)?)
    }

    fn list_kernels(&self) -> Result<Vec<KernelModel>, ClientError> {
        Ok(self.server.kernels.list_kernels()?)
    }

    fn interrupt_kernel(&self, id: &str) -> Result<(), ClientError> {
        Ok(self.server.kernels.interrupt_kernel(id)?)
    }

    fn shutdown_kernel(&self, id: &str) -> Result<(), ClientError> {
        Ok(self.server.kernels.shutdown_kernel(id)?)
    }

    fn connect(&self, kernel_id: &str) -> Result<KernelChannelBus, ClientError> {
        Ok(self.server.connect(kernel_id)?)
    }

    fn send(&self, kernel_id: &str, msg: Message) -> Result<(), ClientError> {
        Ok(self.server.kernels.send_request(kernel_id, msg)?)
    }

    fn dispatch(
        &self,
        kernel_id: &str,
        msg: Message,
        ctx: &ExecutionContext,
    ) -> Result<Option<Message>, ClientError> {
        Ok(self.server.kernels.dispatch(kernel_id, msg, ctx)?.reply)
    }

    fn dispatch_pending(
        &self,
        kernel_id: &str,
        ctx: &ExecutionContext,
    ) -> Result<Option<Message>, ClientError> {
        let pending = self.server.kernels.poll_inbox(kernel_id)?;
        let mut last_reply = None;
        for msg in pending {
            last_reply = self.server.kernels.dispatch(kernel_id, msg, ctx)?.reply;
        }
        Ok(last_reply)
    }
}
