//! The SERVER hub ports (ADR 0018): the middle that speaks BOTH seams —
//! client-facing storage/session/lifecycle ([`ContentsService`],
//! [`SessionManager`], [`KernelManager`] + [`ChannelConnection`] demux) and,
//! toward kernels, drives the kernel-face `KernelBackend` ports. The server
//! STORES the notebook documents (the kernel never sees the `.ipynb`) and
//! locates cells in them (see `application::server::notebook::cell_by_id`).

use async_trait::async_trait;
use dyn_rt_reflect::EntityMap;
use std::rc::Rc;

use super::error::{ContentsError, KernelManagerError, SessionError};
use crate::domain::models::{
    Checkpoint, ContentModel, ContentType, CreateSessionRequest, ExecutionContext, KernelModel,
    PatchSessionRequest, SessionModel,
};
use crate::domain::wire::JupyterMessage;

/// One client's bidirectional connection to a kernel (`WS
/// /api/kernels/{id}/channels` in a server adapter, `MessagePort` in a
/// browser, in-memory elsewhere): `send` a request frame, `subscribe` to the
/// kernel's outgoing frames, `close` to detach (the kernel keeps running).
#[async_trait(?Send)]
pub trait ChannelConnection {
    async fn send(
        &self,
        msg: JupyterMessage,
        ctx: &ExecutionContext,
    ) -> Result<(), KernelManagerError>;

    /// Register a listener for every outgoing frame; returns the unsubscribe.
    fn subscribe(&self, listener: Rc<dyn Fn(JupyterMessage)>) -> Rc<dyn Fn()>;

    fn close(&self);
}

/// Manages active kernel lifecycles and multiplexes their channels (backs
/// `/api/kernels` and `/api/kernels/{id}/*`).
#[async_trait(?Send)]
pub trait KernelManager {
    async fn start_kernel(
        &self,
        name: &str,
        notebook_metadata: Option<EntityMap>,
    ) -> Result<KernelModel, KernelManagerError>;

    async fn get_kernel(&self, id: &str) -> Result<KernelModel, KernelManagerError>;

    async fn list_kernels(&self) -> Result<Vec<KernelModel>, KernelManagerError>;

    async fn interrupt_kernel(&self, id: &str) -> Result<(), KernelManagerError>;

    async fn restart_kernel(&self, id: &str) -> Result<(), KernelManagerError>;

    async fn shutdown_kernel(&self, id: &str) -> Result<(), KernelManagerError>;

    /// Attach a new client connection to a running kernel.
    async fn connect_channels(
        &self,
        id: &str,
    ) -> Result<Box<dyn ChannelConnection>, KernelManagerError>;
}

/// Abstracts notebook/file storage (backs `/api/contents`). The server stores
/// the documents; for `.ipynb` files, `get` parses the document and PRESERVES
/// the custom metadata extensions (`metadata.dynrt`).
#[async_trait(?Send)]
pub trait ContentsService {
    async fn get(
        &self,
        path: &str,
        content: bool,
        file_type: Option<ContentType>,
    ) -> Result<ContentModel, ContentsError>;

    async fn save(&self, path: &str, model: ContentModel) -> Result<ContentModel, ContentsError>;

    async fn create_untitled(
        &self,
        directory_path: &str,
        ext: Option<&str>,
        file_type: Option<ContentType>,
    ) -> Result<ContentModel, ContentsError>;

    async fn rename(&self, old_path: &str, new_path: &str) -> Result<ContentModel, ContentsError>;

    async fn delete(&self, path: &str) -> Result<(), ContentsError>;

    async fn create_checkpoint(&self, path: &str) -> Result<Checkpoint, ContentsError>;

    async fn restore_checkpoint(
        &self,
        path: &str,
        checkpoint_id: &str,
    ) -> Result<(), ContentsError>;
}

/// Binds document paths (ContentsService) to running kernels (KernelManager) so
/// multiple open views of one notebook share one kernel state (backs
/// `/api/sessions`). `create_or_get_session` performs the metadata propagation:
/// fetch the notebook, extract `metadata.dynrt`, boot the kernel with it.
#[async_trait(?Send)]
pub trait SessionManager {
    async fn create_or_get_session(
        &self,
        req: CreateSessionRequest,
    ) -> Result<SessionModel, SessionError>;

    async fn get_session(&self, id: &str) -> Result<SessionModel, SessionError>;

    async fn list_sessions(&self) -> Result<Vec<SessionModel>, SessionError>;

    async fn update_session(
        &self,
        id: &str,
        patch: PatchSessionRequest,
    ) -> Result<SessionModel, SessionError>;

    async fn delete_session(&self, id: &str) -> Result<(), SessionError>;
}
