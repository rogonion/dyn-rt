//! jupyter-server domain, server side: the five port roles (ADR 0019), modeled
//! on the jupyter server REST/WS surface but SYNC and std-only — a ZMQ/WS adapter
//! wraps them later without touching the domain (ADR 0002).

use std::sync::mpsc;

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
/// (the md-router-kernel for dyn-rt markdown, a ZMQ bridge for python, …).
pub trait KernelBackend {
    /// Static metadata for `kernel_info_request`.
    fn info(&self) -> KernelInfo;

    /// Handles one shell/control request. The implementation emits outputs via
    /// the returned broadcasts; the server wraps execution in busy/idle status.
    fn handle(
        &mut self,
        request: &Message,
        ctx: &ExecutionContext,
    ) -> Result<KernelReply, ServerError>;

    /// Interrupt a running execution without tearing down kernel state.
    fn interrupt(&mut self) -> Result<(), ServerError>;

    /// Shut down; `restart=true` re-initializes fresh state under the same id.
    fn shutdown(&mut self, restart: bool) -> Result<(), ServerError>;
}

/// PORT: discovers and instantiates kernels (backs `/api/kernelspecs` and
/// `POST /api/kernels`).
pub trait KernelProvisioner {
    /// Lists the available kernel specs.
    fn list_specs(&self) -> Result<Vec<KernelSpec>, ServerError>;

    /// Launches a kernel of the given spec name, booting with the notebook's
    /// metadata when given.
    fn launch(
        &self,
        kernel_name: &str,
        notebook_metadata: Option<EntityMap>,
    ) -> Result<Box<dyn KernelBackend>, ServerError>;
}

/// PORT: the contents service — the dumb store of notebook/file content
/// (`/api/contents/*`). It never interprets cells.
pub trait ContentsService {
    fn get(&self, path: &str, content: bool) -> Result<ContentModel, ServerError>;
    fn save(&self, path: &str, model: ContentModel) -> Result<ContentModel, ServerError>;
    fn create_untitled(
        &self,
        path: &str,
        ext: Option<&str>,
        file_type: Option<&str>,
    ) -> Result<ContentModel, ServerError>;
    fn rename(&self, old_path: &str, new_path: &str) -> Result<ContentModel, ServerError>;
    fn delete(&self, path: &str) -> Result<(), ServerError>;
    fn create_checkpoint(&self, path: &str) -> Result<Checkpoint, ServerError>;
    fn restore_checkpoint(&self, path: &str, checkpoint_id: &str) -> Result<(), ServerError>;
}

/// PORT: the session manager (`/api/sessions`): binds a notebook path to a
/// running kernel. Creating a session fetches the notebook via the contents
/// service, extracts its metadata, and starts the kernel via the kernel manager.
pub trait SessionManager {
    fn create_or_get(&self, req: CreateSessionRequest) -> Result<SessionModel, ServerError>;
    fn get(&self, id: &str) -> Result<SessionModel, ServerError>;
    fn list(&self) -> Result<Vec<SessionModel>, ServerError>;
    fn update(&self, id: &str, patch: PatchSessionRequest) -> Result<SessionModel, ServerError>;
    fn delete(&self, id: &str) -> Result<(), ServerError>;
}

/// PORT: the kernel manager (`/api/kernels` + WS `/api/kernels/{id}/channels`).
pub trait KernelManager {
    fn start_kernel(
        &self,
        name: &str,
        notebook_metadata: Option<EntityMap>,
    ) -> Result<KernelModel, ServerError>;
    fn get_kernel(&self, id: &str) -> Result<KernelModel, ServerError>;
    fn list_kernels(&self) -> Result<Vec<KernelModel>, ServerError>;
    fn interrupt_kernel(&self, id: &str) -> Result<(), ServerError>;
    fn restart_kernel(&self, id: &str) -> Result<(), ServerError>;
    fn shutdown_kernel(&self, id: &str) -> Result<(), ServerError>;
    /// Pairs a client→kernel request sender with the kernel's broadcast stream.
    fn connect_channels(&self, id: &str) -> Result<KernelChannelBus, ServerError>;

    /// Handles one client message for a kernel: dispatches to the backend with
    /// busy/idle wrapping, broadcasts iopub messages to channel listeners, and
    /// returns the shell/control reply.
    fn dispatch(
        &self,
        kernel_id: &str,
        msg: Message,
        ctx: &ExecutionContext,
    ) -> Result<KernelReply, ServerError>;
}

/// PORT (composite, ADR 0024): what it means to BE a jupyter server — all five
/// role ports at once, plus the composed cross-role operations as default
/// methods. The role ports above remain separate (each is implementable and
/// testable alone); this trait only bundles them, so any server (the
/// in-process one today, a ZMQ/WS adapter later) is one `impl Server for X {}`
/// away from being a full server.
pub trait Server: KernelProvisioner + KernelManager + SessionManager + ContentsService {
    /// Composed REST flow (`POST /api/sessions`): pulls the notebook from
    /// contents for its metadata, then creates-or-gets the session.
    fn open_notebook_session(
        &self,
        path: &str,
        kernel_name: Option<String>,
    ) -> Result<SessionModel, ServerError> {
        let model = ContentsService::get(self, path, true)?;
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
    }

    /// Composed WS flow: handle one client message for a kernel (dispatch +
    /// busy/idle wrapping + broadcasts + reply).
    fn handle(
        &self,
        kernel_id: &str,
        msg: Message,
        ctx: &ExecutionContext,
    ) -> Result<KernelReply, ServerError> {
        self.dispatch(kernel_id, msg, ctx)
    }

    /// Composed: connect a client channel to a kernel
    /// (WS `/api/kernels/{id}/channels`).
    fn connect(&self, kernel_id: &str) -> Result<KernelChannelBus, ServerError> {
        self.connect_channels(kernel_id)
    }
}

/// The two ends of a client↔kernel channel connection (in-process: std mpsc).
pub struct KernelChannelBus {
    /// Client sends requests here.
    pub incoming_tx: mpsc::Sender<Message>,
    /// Client receives the kernel's broadcasts (iopub + shell replies) here.
    pub outgoing_rx: mpsc::Receiver<Message>,
}
