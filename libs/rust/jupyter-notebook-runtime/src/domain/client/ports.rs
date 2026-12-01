//! The CLIENT face ports (client↔server seam, ADR 0018): the requester's life —
//! request emission, reply waiting, deadlines/withdraw, and the save-back of
//! outputs into the stored notebook. A vanilla client (VS Code renderer,
//! JupyterLab) implements these over REST + WS; an in-program client
//! (`adapters::client::in_program`) implements them over the callback seam.

use async_trait::async_trait;
use std::rc::Rc;

use super::error::ClientError;
use crate::domain::models::{
    ContentModel, ContentType, CreateSessionRequest, ExecutionContext, SessionModel,
};
use crate::domain::wire::JupyterMessage;

/// Client-side contents operations (`GET`/`PUT /api/contents/...`): read the
/// stored notebook, save the document back (with merged outputs).
#[async_trait(?Send)]
pub trait ContentsClient {
    async fn get(
        &self,
        path: &str,
        content: bool,
        file_type: Option<ContentType>,
    ) -> Result<ContentModel, ClientError>;

    async fn save(&self, path: &str, model: ContentModel) -> Result<ContentModel, ClientError>;
}

/// Client-side session operations (`POST`/`DELETE /api/sessions/...`).
#[async_trait(?Send)]
pub trait SessionClient {
    async fn create_or_get_session(
        &self,
        req: CreateSessionRequest,
    ) -> Result<SessionModel, ClientError>;

    async fn get_session(&self, id: &str) -> Result<SessionModel, ClientError>;

    async fn delete_session(&self, id: &str) -> Result<(), ClientError>;
}

/// One client channel to a kernel (`WS /api/kernels/{id}/channels`): `send` a
/// request frame, `subscribe` to outgoing frames, `close` to detach.
#[async_trait(?Send)]
pub trait ClientChannel {
    async fn send(&self, msg: JupyterMessage, ctx: &ExecutionContext) -> Result<(), ClientError>;

    /// Register a listener for every incoming frame; returns the unsubscribe.
    fn subscribe(&self, listener: Rc<dyn Fn(JupyterMessage)>) -> Rc<dyn Fn()>;

    fn close(&self);
}

/// Client-side kernel operations: attach a channel, send requests, interrupt /
/// restart / shutdown.
#[async_trait(?Send)]
pub trait KernelClient {
    async fn connect_channels(
        &self,
        kernel_id: &str,
    ) -> Result<Box<dyn ClientChannel>, ClientError>;

    async fn interrupt_kernel(&self, id: &str) -> Result<(), ClientError>;

    async fn restart_kernel(&self, id: &str) -> Result<(), ClientError>;

    async fn shutdown_kernel(&self, id: &str) -> Result<(), ClientError>;
}
