//! The Jupyter Messaging Protocol (v5.4) wire contract (ADR 0017), as plain
//! domain types. Transport-agnostic: a message is carried in memory as
//! [`JupyterMessage`]; JSON-text encoding for WebSocket/stdio adapters is an
//! adapter concern (behind a feature), so the domain has NO serde/serde_json
//! dependency. `content`/`metadata` are reflected entity maps (`EntityMap`),
//! buffers are raw bytes (`Vec<u8>`; adapters may map them to `bytes::Bytes`).
//!
//! The nbformat extension namespace is `metadata.dynrt` (reframed from the
//! spec's generic `custom_runtime`: ADR 0017) — it carries the execution
//! directives (`fn`/`args`/`contract`/`kernel`/`hook`, see notebook-runtime's
//! `domain::nbformat`) plus [`DYNRT_EXPOSE`], the list of registry fn slugs the
//! notebook/cell asks the backend to expose into the execution scope.

use dyn_rt_reflect::EntityMap;

/// Protocol version carried in every header.
pub const PROTOCOL_VERSION: &str = "5.4";

/// The nbformat document/cell `metadata` key.
pub const NB_METADATA: &str = "metadata";
/// The nbformat `cells` key of a notebook document.
pub const NB_CELLS: &str = "cells";

/// The extension namespace inside notebook/cell `metadata`.
pub const DYNRT_METADATA: &str = "dynrt";
/// `metadata.dynrt.expose`: array of fn-registry slugs to expose into the cell
/// execution scope (the spec's `custom_runtime.expose`, reframed — ADR 0017).
pub const DYNRT_EXPOSE: &str = "expose";

// -- msg_type vocabulary (header.msg_type) -----------------------------------

pub const MSG_KERNEL_INFO_REQUEST: &str = "kernel_info_request";
pub const MSG_KERNEL_INFO_REPLY: &str = "kernel_info_reply";
pub const MSG_EXECUTE_REQUEST: &str = "execute_request";
pub const MSG_EXECUTE_REPLY: &str = "execute_reply";
pub const MSG_EXECUTE_INPUT: &str = "execute_input";
pub const MSG_STREAM: &str = "stream";
pub const MSG_DISPLAY_DATA: &str = "display_data";
pub const MSG_EXECUTE_RESULT: &str = "execute_result";
pub const MSG_ERROR: &str = "error";
pub const MSG_STATUS: &str = "status";
pub const MSG_INPUT_REQUEST: &str = "input_request";
pub const MSG_INPUT_REPLY: &str = "input_reply";
pub const MSG_COMPLETE_REQUEST: &str = "complete_request";
pub const MSG_COMPLETE_REPLY: &str = "complete_reply";
pub const MSG_INSPECT_REQUEST: &str = "inspect_request";
pub const MSG_INSPECT_REPLY: &str = "inspect_reply";
pub const MSG_IS_COMPLETE_REQUEST: &str = "is_complete_request";
pub const MSG_IS_COMPLETE_REPLY: &str = "is_complete_reply";
pub const MSG_INTERRUPT_REQUEST: &str = "interrupt_request";
pub const MSG_SHUTDOWN_REQUEST: &str = "shutdown_request";
pub const MSG_SHUTDOWN_REPLY: &str = "shutdown_reply";

// -- content keys --------------------------------------------------------------

pub const CONTENT_CODE: &str = "code";
pub const CONTENT_SILENT: &str = "silent";
pub const CONTENT_STORE_HISTORY: &str = "store_history";
pub const CONTENT_STATUS: &str = "status";
pub const CONTENT_EXECUTION_COUNT: &str = "execution_count";
pub const CONTENT_EXECUTION_STATE: &str = "execution_state";
pub const CONTENT_ENAME: &str = "ename";
pub const CONTENT_EVALUE: &str = "evalue";
pub const CONTENT_TRACEBACK: &str = "traceback";
pub const CONTENT_NAME: &str = "name";
pub const CONTENT_TEXT: &str = "text";
pub const CONTENT_DATA: &str = "data";
pub const CONTENT_METADATA: &str = "metadata";
pub const CONTENT_CELL_ID: &str = "cell_id";
pub const CONTENT_VALUE: &str = "value";
pub const CONTENT_USER_EXPRESSIONS: &str = "user_expressions";

// -- status payload values ------------------------------------------------------

pub const STATE_BUSY: &str = "busy";
pub const STATE_IDLE: &str = "idle";
pub const STATE_STARTING: &str = "starting";
pub const STATE_RESTARTING: &str = "restarting";

/// The five Jupyter channels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JupyterChannel {
    Shell,
    Iopub,
    Stdin,
    Control,
    Heartbeat,
}

impl JupyterChannel {
    pub fn as_str(&self) -> &'static str {
        match self {
            JupyterChannel::Shell => "shell",
            JupyterChannel::Iopub => "iopub",
            JupyterChannel::Stdin => "stdin",
            JupyterChannel::Control => "control",
            JupyterChannel::Heartbeat => "heartbeat",
        }
    }
}

/// The message header: identity + correlation + typing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JupyterHeader {
    pub msg_id: String,
    pub session: String,
    pub username: String,
    /// ISO 8601 timestamp.
    pub date: String,
    pub msg_type: String,
    pub version: String,
}

/// One protocol frame. `parent_header` correlates replies/broadcasts to the
/// request that caused them; `content`/`metadata` are reflected entity maps;
/// `buffers` are raw binary buffers (never JSON-encoded inline).
#[derive(Debug, Clone)]
pub struct JupyterMessage {
    pub header: JupyterHeader,
    pub parent_header: Option<Box<JupyterHeader>>,
    pub metadata: EntityMap,
    pub content: EntityMap,
    pub channel: JupyterChannel,
    pub buffers: Vec<Vec<u8>>,
}

impl JupyterMessage {
    /// An empty-content message with the given header fields.
    pub fn new(header: JupyterHeader, channel: JupyterChannel) -> Self {
        JupyterMessage {
            header,
            parent_header: None,
            metadata: EntityMap::new(),
            content: EntityMap::new(),
            channel,
            buffers: Vec::new(),
        }
    }

    /// This message's header as the parent_header of a reply/broadcast.
    pub fn as_parent(&self) -> Box<JupyterHeader> {
        Box::new(self.header.clone())
    }
}
