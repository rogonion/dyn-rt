//! In-process client transport (ADR 0019/0024): drives any jupyter-server
//! `Server` port directly — the `DefaultJupyterServer` by default, but any
//! custom `impl Server` (or a shared `Arc<dyn Server>`) works too. A wire
//! adapter (WS/REST/ZMQ) implements the same `ClientTransport` port later.

use async_trait::async_trait;
use dyn_rt_jupyter_protocol::domain::Message;
use dyn_rt_jupyter_server::adapters::server::default_server::DefaultJupyterServer;
use dyn_rt_jupyter_server::domain::server::{
    Checkpoint, ContentModel, ContentsService, CreateSessionRequest, ExecutionContext,
    KernelChannelBus, KernelManager, KernelModel, KernelProvisioner, KernelSpec,
    PatchSessionRequest, Server, SessionManager, SessionModel,
};

use crate::domain::client::ClientTransport;
use crate::error::ClientError;

/// Client transport over an in-process server. Generic over the server port
/// (`S: Server`, defaulting to `DefaultJupyterServer`): every operation is a
/// role-port call on the server, so a custom server implementation is driven
/// exactly like the default one.
pub struct InProcessTransport<S: Server = DefaultJupyterServer> {
    server: S,
}

impl<S: Server> InProcessTransport<S> {
    pub fn new(server: S) -> Self {
        InProcessTransport { server }
    }

    pub fn server(&self) -> &S {
        &self.server
    }
}

#[async_trait(?Send)]
impl<S: Server> ClientTransport for InProcessTransport<S> {
    async fn create_session(&self, req: CreateSessionRequest) -> Result<SessionModel, ClientError> {
        Ok(SessionManager::create_or_get(&self.server, req).await?)
    }

    async fn get_session(&self, id: &str) -> Result<SessionModel, ClientError> {
        Ok(SessionManager::get(&self.server, id).await?)
    }

    async fn list_sessions(&self) -> Result<Vec<SessionModel>, ClientError> {
        Ok(SessionManager::list(&self.server).await?)
    }

    async fn update_session(
        &self,
        id: &str,
        patch: PatchSessionRequest,
    ) -> Result<SessionModel, ClientError> {
        Ok(SessionManager::update(&self.server, id, patch).await?)
    }

    async fn delete_session(&self, id: &str) -> Result<(), ClientError> {
        Ok(SessionManager::delete(&self.server, id).await?)
    }

    async fn get_contents(&self, path: &str, content: bool) -> Result<ContentModel, ClientError> {
        Ok(ContentsService::get(&self.server, path, content).await?)
    }

    async fn save_contents(
        &self,
        path: &str,
        model: ContentModel,
    ) -> Result<ContentModel, ClientError> {
        Ok(ContentsService::save(&self.server, path, model).await?)
    }

    async fn create_untitled(
        &self,
        path: &str,
        ext: Option<&str>,
        file_type: Option<&str>,
    ) -> Result<ContentModel, ClientError> {
        Ok(ContentsService::create_untitled(&self.server, path, ext, file_type).await?)
    }

    async fn rename_contents(
        &self,
        old_path: &str,
        new_path: &str,
    ) -> Result<ContentModel, ClientError> {
        Ok(ContentsService::rename(&self.server, old_path, new_path).await?)
    }

    async fn delete_contents(&self, path: &str) -> Result<(), ClientError> {
        Ok(ContentsService::delete(&self.server, path).await?)
    }

    async fn create_checkpoint(&self, path: &str) -> Result<Checkpoint, ClientError> {
        Ok(ContentsService::create_checkpoint(&self.server, path).await?)
    }

    async fn list_kernel_specs(&self) -> Result<Vec<KernelSpec>, ClientError> {
        Ok(KernelProvisioner::list_specs(&self.server)?)
    }

    async fn start_kernel(&self, name: &str) -> Result<KernelModel, ClientError> {
        Ok(KernelManager::start_kernel(&self.server, name, None).await?)
    }

    async fn list_kernels(&self) -> Result<Vec<KernelModel>, ClientError> {
        Ok(KernelManager::list_kernels(&self.server).await?)
    }

    async fn interrupt_kernel(&self, id: &str) -> Result<(), ClientError> {
        Ok(KernelManager::interrupt_kernel(&self.server, id).await?)
    }

    async fn shutdown_kernel(&self, id: &str) -> Result<(), ClientError> {
        Ok(KernelManager::shutdown_kernel(&self.server, id).await?)
    }

    async fn connect(&self, kernel_id: &str) -> Result<KernelChannelBus, ClientError> {
        Ok(Server::connect(&self.server, kernel_id).await?)
    }

    async fn send(&self, kernel_id: &str, msg: Message) -> Result<(), ClientError> {
        Ok(KernelManager::send_request(&self.server, kernel_id, msg).await?)
    }

    async fn dispatch(
        &self,
        kernel_id: &str,
        msg: Message,
        ctx: &ExecutionContext,
    ) -> Result<Option<Message>, ClientError> {
        Ok(KernelManager::dispatch(&self.server, kernel_id, msg, ctx)
            .await?
            .reply)
    }

    async fn dispatch_pending(
        &self,
        kernel_id: &str,
        ctx: &ExecutionContext,
    ) -> Result<Option<Message>, ClientError> {
        let pending = KernelManager::poll_inbox(&self.server, kernel_id).await?;
        let mut last_reply = None;
        for msg in pending {
            last_reply = KernelManager::dispatch(&self.server, kernel_id, msg, ctx)
                .await?
                .reply;
        }
        Ok(last_reply)
    }
}
