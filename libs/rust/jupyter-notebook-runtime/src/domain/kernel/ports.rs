//! The KERNEL face (server↔kernel seam, ADR 0018): the Jupyter `MessageSink`
//! (the callback seam — the only transport abstraction), `KernelBackend` (with
//! the protocol state machine as a provided `handle_request`), and
//! `KernelProvisioner`. The absorbed in-process execution core
//! (`Locator`/`KernelDispatcher`/`NotebookRuntime`, was the notebook-runtime
//! module) is DELETED — path-notebook/schema execute hook references as
//! `execute_request` frames through the server instead (ADR 0018 amendment 3).
//!
//! Async without an executor dependency: `#[async_trait(?Send)]` desugars the
//! `async fn`s into boxed futures, keeping every trait dyn-compatible and the
//! domain free of any runtime (ADR 0002 amended).

use async_trait::async_trait;
use dyn_rt_reflect::{EntityMap, box_reflect};

use super::error::{KernelBackendError, ProvisionerError};
use crate::domain::models::{ExecutionContext, KernelInfo, KernelSpec};
use crate::domain::wire::{
    CONTENT_EXECUTION_STATE, CONTENT_STATUS, JupyterChannel, JupyterMessage, MSG_EXECUTE_REQUEST,
    MSG_KERNEL_INFO_REPLY, MSG_KERNEL_INFO_REQUEST, MSG_STATUS, STATE_BUSY, STATE_IDLE, reply,
};

// ---------------------------------------------------------------------------
// Jupyter kernel face
// ---------------------------------------------------------------------------

/// The outgoing-message sink: the transport-agnostic `emit` of the spec — the
/// ONLY transport abstraction (the callback seam). Every message a backend
/// produces (iopub broadcasts AND shell replies) goes through here; a server
/// adapter fans it out to WebSocket clients, an in-memory adapter collects it.
pub trait MessageSink {
    fn emit(&self, msg: JupyterMessage);
}

impl<F: Fn(JupyterMessage)> MessageSink for F {
    fn emit(&self, msg: JupyterMessage) {
        self(msg)
    }
}

/// A single language runtime instance: one per launched kernel, handling
/// protocol frames. The protocol state machine is a PROVIDED `handle_request`
/// (the TS abstract class's boilerplate): it answers `kernel_info_request`,
/// wraps `execute_request` in `busy`/`idle` status broadcasts (guaranteed, even
/// on error), and delegates everything else to `on_control_or_shell`. All
/// emitted messages carry `parent_header` = the request's header.
#[async_trait(?Send)]
pub trait KernelBackend {
    /// Static metadata for `kernel_info_request`.
    fn info(&self) -> KernelInfo;

    /// Downcast hook (same pattern as `Reflect::reflect_as_any`): lets
    /// in-program code reach a kernel-level extension port — e.g.
    /// `backend.as_any().downcast_ref::<dyn FnRegistry>()` — without
    /// touching the wire. `KernelModel` itself stays the vanilla wire shape.
    fn as_any(&self) -> &dyn std::any::Any;

    /// Current execution count (backends with state override; default 0).
    fn execution_count(&self) -> u64 {
        0
    }

    /// Record one execution (unless `silent`) and return the count to stamp on
    /// `execute_input`/`execute_reply`. Default: untracked (returns 0).
    fn record_execution(&self, _silent: bool) -> u64 {
        0
    }

    /// Entry point for one incoming frame. Provided: dispatches on `msg_type`.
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
                content.insert(CONTENT_STATUS, box_reflect("ok".to_string()));
                content.insert("protocol_version", box_reflect(info.protocol_version));
                content.insert("implementation", box_reflect(info.implementation));
                content.insert(
                    "implementation_version",
                    box_reflect(info.implementation_version),
                );
                content.insert("banner", box_reflect(info.banner));
                let mut language = EntityMap::new();
                language.insert("name", box_reflect(info.language_info.name));
                language.insert("version", box_reflect(info.language_info.version));
                language.insert("mimetype", box_reflect(info.language_info.mimetype));
                language.insert(
                    "file_extension",
                    box_reflect(info.language_info.file_extension),
                );
                content.insert("language_info", box_reflect(language));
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
                busy.insert(CONTENT_EXECUTION_STATE, box_reflect(STATE_BUSY.to_string()));
                sink.emit(reply(&msg, JupyterChannel::Iopub, MSG_STATUS, busy));
                let result = self.on_execute(msg.clone(), ctx, sink).await;
                let mut idle = EntityMap::new();
                idle.insert(CONTENT_EXECUTION_STATE, box_reflect(STATE_IDLE.to_string()));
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
