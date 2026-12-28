//! jupyter-server domain, server side: the five port roles (ADR 0019), modeled
//! on the jupyter server REST/WS surface. ASYNC-FIRST (ADR 0025): every port
//! method that does work returns a future, so a wire (WS/REST/ZMQ) adapter or
//! a remote proxy kernel can implement the same ports without touching the
//! domain; pure accessors/metadata (`info`, `list_specs`, `provisioner`) stay
//! sync. Executors are never a dependency of this crate — futures are values
//! the caller polls.

use std::sync::{Arc, mpsc};

use async_trait::async_trait;
use dyn_rt_jupyter_protocol::domain::Message;
use dyn_rt_reflect::EntityMap;

use super::models::{
    Checkpoint, Content, ContentModel, CreateSessionRequest, KernelInfo, KernelModel, KernelSpec,
    PatchSessionRequest, SessionModel,
};
use crate::error::ServerError;

/// Per-session execution context handed to kernels: the session id plus the
/// notebook/cell metadata extracted by the session manager. The dyn-rt core
/// never requires the metadata — the code string is the carrier (ADR 0018) —
/// but the fields exist for protocol fidelity.
#[derive(Debug, Clone, Default)]
pub struct ExecutionContext {
    pub session_id: String,
    pub notebook_metadata: Option<EntityMap>,
    pub cell_metadata: Option<EntityMap>,
}

/// What a kernel produces for one request: an optional shell/control reply plus
/// the iopub broadcasts (status/outputs), in order.
#[derive(Debug, Default)]
pub struct KernelReply {
    pub reply: Option<Message>,
    pub broadcasts: Vec<Message>,
}

/// PORT: a running kernel's execution engine. One impl per language strategy
/// (the md-router-kernel for dyn-rt markdown, a ZMQ bridge for python, a remote
/// proxy for a kernel living on another host, …). `handle` is async so a backend
/// may perform I/O (in-process kernels just return a ready future).
#[async_trait(?Send)]
pub trait KernelBackend {
    /// Static metadata for `kernel_info_request` (pure, sync).
    fn info(&self) -> KernelInfo;

    /// Handles one shell/control request. The implementation emits outputs via
    /// the returned broadcasts; the server wraps execution in busy/idle status.
    async fn handle(
        &mut self,
        request: &Message,
        ctx: &ExecutionContext,
    ) -> Result<KernelReply, ServerError>;

    /// Interrupt a running execution without tearing down kernel state.
    async fn interrupt(&mut self) -> Result<(), ServerError>;

    /// Shut down; `restart=true` re-initializes fresh state under the same id.
    async fn shutdown(&mut self, restart: bool) -> Result<(), ServerError>;
}

/// PORT: discovers and instantiates kernels (backs `/api/kernelspecs` and
/// `POST /api/kernels`).
#[async_trait(?Send)]
pub trait KernelProvisioner {
    /// Lists the available kernel specs (pure metadata, sync).
    fn list_specs(&self) -> Result<Vec<KernelSpec>, ServerError>;

    /// Launches a kernel of the given spec name, booting with the notebook's
    /// metadata when given. Async: launching may start a process or open a
    /// remote connection.
    async fn launch(
        &self,
        kernel_name: &str,
        notebook_metadata: Option<EntityMap>,
    ) -> Result<Box<dyn KernelBackend>, ServerError>;
}

/// PORT: the contents service — the dumb store of notebook/file content
/// (`/api/contents/*`). It never interprets cells. Async: the store may be a
/// local FS, an in-memory map, or a remote contents API.
#[async_trait(?Send)]
pub trait ContentsService {
    async fn get(&self, path: &str, content: bool) -> Result<ContentModel, ServerError>;
    async fn save(&self, path: &str, model: ContentModel) -> Result<ContentModel, ServerError>;
    async fn create_untitled(
        &self,
        path: &str,
        ext: Option<&str>,
        file_type: Option<&str>,
    ) -> Result<ContentModel, ServerError>;
    async fn rename(&self, old_path: &str, new_path: &str) -> Result<ContentModel, ServerError>;
    async fn delete(&self, path: &str) -> Result<(), ServerError>;
    async fn create_checkpoint(&self, path: &str) -> Result<Checkpoint, ServerError>;
    async fn restore_checkpoint(&self, path: &str, checkpoint_id: &str) -> Result<(), ServerError>;
}

/// PORT: the session manager (`/api/sessions`): binds a notebook path to a
/// running kernel. Creating a session fetches the notebook via the contents
/// service, extracts its metadata, and starts the kernel via the kernel manager.
#[async_trait(?Send)]
pub trait SessionManager {
    async fn create_or_get(&self, req: CreateSessionRequest) -> Result<SessionModel, ServerError>;
    async fn get(&self, id: &str) -> Result<SessionModel, ServerError>;
    async fn list(&self) -> Result<Vec<SessionModel>, ServerError>;
    async fn update(
        &self,
        id: &str,
        patch: PatchSessionRequest,
    ) -> Result<SessionModel, ServerError>;
    async fn delete(&self, id: &str) -> Result<(), ServerError>;
}

/// PORT: the kernel manager (`/api/kernels` + WS `/api/kernels/{id}/channels`).
#[async_trait(?Send)]
pub trait KernelManager {
    async fn start_kernel(
        &self,
        name: &str,
        notebook_metadata: Option<EntityMap>,
    ) -> Result<KernelModel, ServerError>;
    async fn get_kernel(&self, id: &str) -> Result<KernelModel, ServerError>;
    async fn list_kernels(&self) -> Result<Vec<KernelModel>, ServerError>;
    async fn interrupt_kernel(&self, id: &str) -> Result<(), ServerError>;
    async fn restart_kernel(&self, id: &str) -> Result<(), ServerError>;
    async fn shutdown_kernel(&self, id: &str) -> Result<(), ServerError>;
    /// Pairs a client→kernel request sender with the kernel's broadcast stream.
    async fn connect_channels(&self, id: &str) -> Result<KernelChannelBus, ServerError>;

    /// Handles one client message for a kernel: dispatches to the backend with
    /// busy/idle wrapping, broadcasts iopub messages to channel listeners, and
    /// returns the shell/control reply.
    async fn dispatch(
        &self,
        kernel_id: &str,
        msg: Message,
        ctx: &ExecutionContext,
    ) -> Result<KernelReply, ServerError>;

    /// The provisioner this manager launches kernels from (backs
    /// `/api/kernelspecs`). Pure accessor, sync.
    fn provisioner(&self) -> &dyn KernelProvisioner;

    /// Sends one client request into the kernel's inbox (the client→kernel
    /// channel end, shared by all connections).
    async fn send_request(&self, kernel_id: &str, msg: Message) -> Result<(), ServerError>;

    /// Drains pending client requests from a kernel's inbox (the in-process
    /// server loop: read requests here, dispatch each, deliver replies).
    async fn poll_inbox(&self, kernel_id: &str) -> Result<Vec<Message>, ServerError>;

    /// Start-or-get: the id of the running kernel of spec `name`, launching it
    /// first when needed. A kernel of that name currently checked out (mid-
    /// dispatch) is not listed, so a re-entrant proxy hop starts a fresh
    /// instance — the stamp chain is the loop guard.
    async fn kernel_id_for_name(&self, name: &str) -> Result<String, ServerError> {
        if let Some(model) = self
            .list_kernels()
            .await?
            .into_iter()
            .find(|k| k.name == name)
        {
            return Ok(model.id);
        }
        Ok(self.start_kernel(name, None).await?.id)
    }

    /// Routes one client message to the kernel of spec `name` (starting it if
    /// needed) — the server-side half of middleware-kernel proxying: the
    /// downstream kernel is a normal server kernel, dispatched exactly like a
    /// session-bound one. Async so the downstream kernel may be remote.
    async fn dispatch_by_name(
        &self,
        name: &str,
        request: Message,
        ctx: &ExecutionContext,
    ) -> Result<KernelReply, ServerError> {
        let id = self.kernel_id_for_name(name).await?;
        self.dispatch(&id, request, ctx).await
    }
}

/// PORT (composite, ADR 0024): what it means to BE a jupyter server — all five
/// role ports at once, plus the composed cross-role operations as default
/// methods. The role ports above remain separate (each is implementable and
/// testable alone); this trait only bundles them, so any server (the
/// in-process one today, a ZMQ/WS adapter or remote host later) is one
/// `impl Server for X {}` away from being a full server.
#[async_trait(?Send)]
pub trait Server: KernelProvisioner + KernelManager + SessionManager + ContentsService {
    /// Composed REST flow (`POST /api/sessions`): pulls the notebook from
    /// contents for its metadata, then creates-or-gets the session.
    async fn open_notebook_session(
        &self,
        path: &str,
        kernel_name: Option<String>,
    ) -> Result<SessionModel, ServerError> {
        let model = ContentsService::get(self, path, true).await?;
        let notebook_metadata = match &model.content {
            Content::Notebook(notebook) => notebook.metadata().cloned(),
            _ => None,
        };
        SessionManager::create_or_get(
            self,
            CreateSessionRequest {
                path: path.to_string(),
                kernel_name,
                notebook_metadata,
            },
        )
        .await
    }

    /// Composed WS flow: handle one client message for a kernel (dispatch +
    /// busy/idle wrapping + broadcasts + reply).
    async fn handle(
        &self,
        kernel_id: &str,
        msg: Message,
        ctx: &ExecutionContext,
    ) -> Result<KernelReply, ServerError> {
        KernelManager::dispatch(self, kernel_id, msg, ctx).await
    }

    /// Composed: connect a client channel to a kernel
    /// (WS `/api/kernels/{id}/channels`).
    async fn connect(&self, kernel_id: &str) -> Result<KernelChannelBus, ServerError> {
        KernelManager::connect_channels(self, kernel_id).await
    }
}

/// The two ends of a client↔kernel channel connection (in-process: std mpsc).
pub struct KernelChannelBus {
    /// Client sends requests here.
    pub incoming_tx: mpsc::Sender<Message>,
    /// Client receives the kernel's broadcasts (iopub + shell replies) here.
    pub outgoing_rx: mpsc::Receiver<Message>,
}

// Forwarding impls over Arc: a shared `Arc<dyn Server>` (or `Arc<dyn
// KernelManager>`, …) is itself a full port, so composition roots (the
// dyn-rt-stack and other composition roots) can hold servers and sub-ports
// behind one handle and still swap any piece (ADR 0024).

#[async_trait(?Send)]
impl<T: KernelProvisioner + ?Sized> KernelProvisioner for Arc<T> {
    fn list_specs(&self) -> Result<Vec<KernelSpec>, ServerError> {
        (**self).list_specs()
    }

    async fn launch(
        &self,
        kernel_name: &str,
        notebook_metadata: Option<EntityMap>,
    ) -> Result<Box<dyn KernelBackend>, ServerError> {
        (**self).launch(kernel_name, notebook_metadata).await
    }
}

#[async_trait(?Send)]
impl<T: KernelManager + ?Sized> KernelManager for Arc<T> {
    async fn start_kernel(
        &self,
        name: &str,
        notebook_metadata: Option<EntityMap>,
    ) -> Result<KernelModel, ServerError> {
        (**self).start_kernel(name, notebook_metadata).await
    }

    async fn get_kernel(&self, id: &str) -> Result<KernelModel, ServerError> {
        (**self).get_kernel(id).await
    }

    async fn list_kernels(&self) -> Result<Vec<KernelModel>, ServerError> {
        (**self).list_kernels().await
    }

    async fn interrupt_kernel(&self, id: &str) -> Result<(), ServerError> {
        (**self).interrupt_kernel(id).await
    }

    async fn restart_kernel(&self, id: &str) -> Result<(), ServerError> {
        (**self).restart_kernel(id).await
    }

    async fn shutdown_kernel(&self, id: &str) -> Result<(), ServerError> {
        (**self).shutdown_kernel(id).await
    }

    async fn connect_channels(&self, id: &str) -> Result<KernelChannelBus, ServerError> {
        (**self).connect_channels(id).await
    }

    async fn dispatch(
        &self,
        kernel_id: &str,
        msg: Message,
        ctx: &ExecutionContext,
    ) -> Result<KernelReply, ServerError> {
        (**self).dispatch(kernel_id, msg, ctx).await
    }

    fn provisioner(&self) -> &dyn KernelProvisioner {
        (**self).provisioner()
    }

    async fn send_request(&self, kernel_id: &str, msg: Message) -> Result<(), ServerError> {
        (**self).send_request(kernel_id, msg).await
    }

    async fn poll_inbox(&self, kernel_id: &str) -> Result<Vec<Message>, ServerError> {
        (**self).poll_inbox(kernel_id).await
    }
}

#[async_trait(?Send)]
impl<T: SessionManager + ?Sized> SessionManager for Arc<T> {
    async fn create_or_get(&self, req: CreateSessionRequest) -> Result<SessionModel, ServerError> {
        (**self).create_or_get(req).await
    }

    async fn get(&self, id: &str) -> Result<SessionModel, ServerError> {
        (**self).get(id).await
    }

    async fn list(&self) -> Result<Vec<SessionModel>, ServerError> {
        (**self).list().await
    }

    async fn update(
        &self,
        id: &str,
        patch: PatchSessionRequest,
    ) -> Result<SessionModel, ServerError> {
        (**self).update(id, patch).await
    }

    async fn delete(&self, id: &str) -> Result<(), ServerError> {
        (**self).delete(id).await
    }
}

#[async_trait(?Send)]
impl<T: ContentsService + ?Sized> ContentsService for Arc<T> {
    async fn get(&self, path: &str, content: bool) -> Result<ContentModel, ServerError> {
        (**self).get(path, content).await
    }

    async fn save(&self, path: &str, model: ContentModel) -> Result<ContentModel, ServerError> {
        (**self).save(path, model).await
    }

    async fn create_untitled(
        &self,
        path: &str,
        ext: Option<&str>,
        file_type: Option<&str>,
    ) -> Result<ContentModel, ServerError> {
        (**self).create_untitled(path, ext, file_type).await
    }

    async fn rename(&self, old_path: &str, new_path: &str) -> Result<ContentModel, ServerError> {
        (**self).rename(old_path, new_path).await
    }

    async fn delete(&self, path: &str) -> Result<(), ServerError> {
        (**self).delete(path).await
    }

    async fn create_checkpoint(&self, path: &str) -> Result<Checkpoint, ServerError> {
        (**self).create_checkpoint(path).await
    }

    async fn restore_checkpoint(&self, path: &str, checkpoint_id: &str) -> Result<(), ServerError> {
        (**self).restore_checkpoint(path, checkpoint_id).await
    }
}

#[async_trait(?Send)]
impl<T: Server + ?Sized> Server for Arc<T> {}
