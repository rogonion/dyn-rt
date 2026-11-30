//! The server-side ports (ADR 0017), transport-agnostic like the TypeScript
//! reference spec: messages flow through a [`MessageSink`], client connections
//! through [`ChannelConnection`]. In-memory, WebSocket, stdio and ZMQ
//! implementations are all adapters behind these traits.
//!
//! Async without an executor dependency: `#[async_trait(?Send)]` desugars the
//! `async fn`s into boxed futures, keeping every trait dyn-compatible and the
//! domain free of any runtime (ADR 0002 amended, same as notebook-runtime).

use async_trait::async_trait;
use dyn_rt_reflect::EntityMap;
use std::rc::Rc;

use super::error::{
    ContentsError, KernelBackendError, KernelManagerError, ProvisionerError, SessionError,
};
use super::models::{
    Checkpoint, ContentModel, ContentType, CreateSessionRequest, ExecutionContext, KernelInfo,
    KernelModel, KernelSpec, PatchSessionRequest, SessionModel,
};
use super::wire::{
    CONTENT_EXECUTION_STATE, CONTENT_STATUS, JupyterChannel, JupyterMessage, MSG_EXECUTE_REQUEST,
    MSG_KERNEL_INFO_REPLY, MSG_KERNEL_INFO_REQUEST, MSG_STATUS, STATE_BUSY, STATE_IDLE,
};
use crate::application::message::reply;

/// The outgoing-message sink: the transport-agnostic `emit` of the TypeScript
/// spec. Every message a backend produces (iopub broadcasts AND shell replies)
/// goes through here; a server adapter would fan it out to WebSocket clients,
/// an in-memory adapter collects it.
pub trait MessageSink {
    fn emit(&self, msg: JupyterMessage);
}

impl<F: Fn(JupyterMessage)> MessageSink for F {
    fn emit(&self, msg: JupyterMessage) {
        self(msg)
    }
}

/// A single language runtime instance (the spec's `KernelBackend`): one per
/// launched kernel, handling protocol frames. The protocol state machine is a
/// PROVIDED `handle_request` (the TS abstract class's boilerplate): it answers
/// `kernel_info_request`, wraps `execute_request` in `busy`/`idle` status
/// broadcasts (guaranteed, even on error), and delegates everything else to
/// [`KernelBackend::on_control_or_shell`]. Custom backends implement
/// `on_execute`/`on_control_or_shell`/`send_stdin`/`interrupt`/`shutdown`.
#[async_trait(?Send)]
pub trait KernelBackend {
    /// Static metadata for `kernel_info_request`.
    fn info(&self) -> KernelInfo;

    /// Current execution count (backends with state override; default 0 =
    /// untracked).
    fn execution_count(&self) -> u64 {
        0
    }

    /// Record one execution (unless `silent`) and return the count to stamp on
    /// `execute_input`/`execute_reply`. Default: untracked (returns 0).
    fn record_execution(&self, _silent: bool) -> u64 {
        0
    }

    /// Entry point for one incoming frame. Provided: dispatches on
    /// `msg_type` — `kernel_info_request` is answered directly; `execute_request`
    /// emits `status: busy`, runs [`KernelBackend::on_execute`], and guarantees
    /// `status: idle` afterwards; everything else goes to
    /// [`KernelBackend::on_control_or_shell`]. All emitted messages carry
    /// `parent_header` = the request's header.
    async fn handle_request(
        &self,
        msg: JupyterMessage,
        ctx: &ExecutionContext,
        sink: &dyn MessageSink,
    ) -> Result<(), KernelBackendError> {
        match msg.header.msg_type.as_str() {
            MSG_KERNEL_INFO_REQUEST => {
                let info = self.info();
                let mut content = EntityMap::new();
                content.insert(
                    CONTENT_STATUS,
                    dyn_rt_reflect::box_reflect("ok".to_string()),
                );
                content.insert(
                    "protocol_version",
                    dyn_rt_reflect::box_reflect(info.protocol_version),
                );
                content.insert(
                    "implementation",
                    dyn_rt_reflect::box_reflect(info.implementation),
                );
                content.insert(
                    "implementation_version",
                    dyn_rt_reflect::box_reflect(info.implementation_version),
                );
                content.insert("banner", dyn_rt_reflect::box_reflect(info.banner));
                let mut language = EntityMap::new();
                language.insert("name", dyn_rt_reflect::box_reflect(info.language_info.name));
                language.insert(
                    "version",
                    dyn_rt_reflect::box_reflect(info.language_info.version),
                );
                language.insert(
                    "mimetype",
                    dyn_rt_reflect::box_reflect(info.language_info.mimetype),
                );
                language.insert(
                    "file_extension",
                    dyn_rt_reflect::box_reflect(info.language_info.file_extension),
                );
                content.insert("language_info", dyn_rt_reflect::box_reflect(language));
                sink.emit(reply(
                    &msg,
                    JupyterChannel::Shell,
                    MSG_KERNEL_INFO_REPLY,
                    content,
                ));
                Ok(())
            }
            MSG_EXECUTE_REQUEST => {
                let mut busy = EntityMap::new();
                busy.insert(
                    CONTENT_EXECUTION_STATE,
                    dyn_rt_reflect::box_reflect(STATE_BUSY.to_string()),
                );
                sink.emit(reply(&msg, JupyterChannel::Iopub, MSG_STATUS, busy));
                let result = self.on_execute(msg.clone(), ctx, sink).await;
                let mut idle = EntityMap::new();
                idle.insert(
                    CONTENT_EXECUTION_STATE,
                    dyn_rt_reflect::box_reflect(STATE_IDLE.to_string()),
                );
                sink.emit(reply(&msg, JupyterChannel::Iopub, MSG_STATUS, idle));
                result
            }
            _ => self.on_control_or_shell(msg, ctx, sink).await,
        }
    }

    /// Execute one cell: emits `execute_input`, stream/result/error outputs on
    /// iopub, and the `execute_reply` on shell.
    async fn on_execute(
        &self,
        msg: JupyterMessage,
        ctx: &ExecutionContext,
        sink: &dyn MessageSink,
    ) -> Result<(), KernelBackendError>;

    /// Non-execution frames: completion, inspection, is_complete, custom RPC.
    async fn on_control_or_shell(
        &self,
        msg: JupyterMessage,
        ctx: &ExecutionContext,
        sink: &dyn MessageSink,
    ) -> Result<(), KernelBackendError>;

    /// Deliver an `input_reply` to a paused execution.
    async fn send_stdin(&self, msg: JupyterMessage) -> Result<(), KernelBackendError>;

    /// Signal the runtime to halt active evaluation without tearing down state.
    async fn interrupt(&self) -> Result<(), KernelBackendError>;

    /// Terminate; `restart: true` re-initializes clean state.
    async fn shutdown(&self, restart: bool) -> Result<(), KernelBackendError>;
}

/// Discovers available language runtimes and instantiates [`KernelBackend`]s
/// (`GET /api/kernelspecs` + kernel launch).
#[async_trait(?Send)]
pub trait KernelProvisioner {
    async fn list_specs(&self) -> Result<Vec<KernelSpec>, ProvisionerError>;

    /// Boot a backend, injecting the notebook's custom metadata (e.g.
    /// `metadata.dynrt.expose`) as host bindings.
    async fn launch(
        &self,
        kernel_name: &str,
        notebook_metadata: Option<EntityMap>,
    ) -> Result<Box<dyn KernelBackend>, ProvisionerError>;
}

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

/// Abstracts notebook/file storage (backs `/api/contents`). For `.ipynb`
/// files, `get` parses the document and PRESERVES the custom metadata
/// extensions (`metadata.dynrt`).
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
