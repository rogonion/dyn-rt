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

use dyn_rt_reflect::{EntityMap, Reflect};

/// Protocol version carried in every header.
pub const PROTOCOL_VERSION: &str = "5.4";

// -- nbformat cell/reference key contract --------------------------------------
// Absorbed from the notebook-runtime module (ADR 0018): the execution unit is a
// CELL inside a notebook document (`EntityMap` with `cells`/`metadata`). These
// are the key constants of that contract.

/// Reference keys: `{notebook, cell}`.
pub const REF_NOTEBOOK: &str = "notebook";
pub const REF_CELL: &str = "cell";

/// Cell keys (nbformat).
pub const CELL_TYPE: &str = "cell_type";
pub const CELL_ID: &str = "id";
pub const CELL_SOURCE: &str = "source";
pub const CELL_METADATA: &str = "metadata";
pub const CELL_OUTPUTS: &str = "outputs";
pub const CELL_EXECUTION_COUNT: &str = "execution_count";

/// `metadata.dynrt` extension keys (execution directives).
pub const DYNRT_CONTRACT: &str = "contract";
pub const DYNRT_FN: &str = "fn";
pub const DYNRT_ARGS: &str = "args";
pub const DYNRT_HOOK: &str = "hook";
pub const DYNRT_KERNEL: &str = "kernel";
pub const DYNRT_HANDLER: &str = "handler";
pub const DYNRT_LOCATOR: &str = "locator";
pub const DYNRT_LOCATORS: &str = "locators";
pub const DYNRT_KERNELS: &str = "kernels";
/// `metadata.dynrt.register` / `unregister` (kernel-level fn-registry ops;
/// in-program only — a wire client can invoke but never register native fns).
pub const DYNRT_REGISTER: &str = "register";
pub const DYNRT_UNREGISTER: &str = "unregister";
/// `metadata.dynrt.fns`: fn slug list (list-fns reply payload).
pub const DYNRT_FNS: &str = "fns";
/// Kernel-registry extension payload keys (server-level, ADR 0018
/// `domain::extensions::kernel_registry`): the kernel `spec` entity and the
/// `enabled` flag.
pub const DYNRT_SPEC: &str = "spec";
pub const DYNRT_ENABLED: &str = "enabled";

/// Reserved mime key in an output's `data` bundle that carries a directive.
pub const DIRECTIVE_MIME: &str = "application/vnd.dynrt.directive+json";

/// Set `metadata.dynrt.<key> = value` on `cell` (nested maps created as needed).
pub fn set_dynrt(cell: &mut EntityMap, key: &str, value: Box<dyn Reflect>) {
    if !cell.contains_key(CELL_METADATA) {
        cell.insert(CELL_METADATA, dyn_rt_reflect::box_reflect(EntityMap::new()));
    }
    let metadata = cell
        .get_mut(CELL_METADATA)
        .and_then(|value| value.reflect_as_any_mut().downcast_mut::<EntityMap>())
        .expect("metadata slot was just created as an EntityMap");
    if !metadata.contains_key(DYNRT_METADATA) {
        metadata.insert(
            DYNRT_METADATA,
            dyn_rt_reflect::box_reflect(EntityMap::new()),
        );
    }
    let dynrt = metadata
        .get_mut(DYNRT_METADATA)
        .and_then(|value| value.reflect_as_any_mut().downcast_mut::<EntityMap>())
        .expect("dynrt slot was just created as an EntityMap");
    dynrt.insert(key, value);
}

/// The resolved-kernel id recorded at `metadata.dynrt.kernel`, when present.
pub fn kernel_id_of(cell: &EntityMap) -> Option<&str> {
    cell.get(CELL_METADATA)
        .and_then(|metadata| metadata.reflect_as_any().downcast_ref::<EntityMap>())
        .and_then(|metadata| metadata.get(DYNRT_METADATA))
        .and_then(|dynrt| dynrt.reflect_as_any().downcast_ref::<EntityMap>())
        .and_then(|dynrt| dynrt.get_str(DYNRT_KERNEL))
}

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

// -- vendor extension msg_types (ADR 0018 `domain::extensions`) ---------------
// These extend the base protocol WITHOUT adding to or modifying it: vanilla
// clients never send them and ignore the replies; vanilla servers pass
// unknown shell/control frames through. The `dynrt.*` prefix is the vendor
// namespace. Kernel-registry ops are handled by the SERVER (Side::Server) and
// never forwarded to a kernel; fn-registry ops are kernel-bound.

pub const MSG_DYNRT_LIST_KERNELS_REQUEST: &str = "dynrt.list_kernels_request";
pub const MSG_DYNRT_LIST_KERNELS_REPLY: &str = "dynrt.list_kernels_reply";
pub const MSG_DYNRT_REGISTER_KERNEL_REQUEST: &str = "dynrt.register_kernel_request";
pub const MSG_DYNRT_REGISTER_KERNEL_REPLY: &str = "dynrt.register_kernel_reply";
pub const MSG_DYNRT_REMOVE_KERNEL_REQUEST: &str = "dynrt.remove_kernel_request";
pub const MSG_DYNRT_REMOVE_KERNEL_REPLY: &str = "dynrt.remove_kernel_reply";
pub const MSG_DYNRT_SET_KERNEL_ENABLED_REQUEST: &str = "dynrt.set_kernel_enabled_request";
pub const MSG_DYNRT_SET_KERNEL_ENABLED_REPLY: &str = "dynrt.set_kernel_enabled_reply";
pub const MSG_DYNRT_LIST_FNS_REQUEST: &str = "dynrt.list_fns_request";
pub const MSG_DYNRT_LIST_FNS_REPLY: &str = "dynrt.list_fns_reply";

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

// -- side declaration (ADR 0018) ----------------------------------------------

/// Which side of the client/server/kernel split a contract key belongs to
/// (the pivot's assignment rule: "if this were two processes, where would it
/// run?"). Every extension key declares a home side — no extension may blur
/// the boundary.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    /// The requester's life: request emission, waiters, deadlines, display.
    Client,
    /// The middle/hub and the kernel's life: storage, sessions, lifecycle,
    /// execution, demux, io publication.
    Server,
    /// The universal wire contract both seams speak.
    Shared,
}

impl Side {
    pub fn as_str(&self) -> &'static str {
        match self {
            Side::Client => "client",
            Side::Server => "server",
            Side::Shared => "shared",
        }
    }
}

/// The declared home side of a contract key (`metadata.dynrt.*`, content keys,
/// msg types). Unknown keys default to [`Side::Shared`] (wire vocabulary).
pub fn declared_side(key: &str) -> Side {
    match key {
        // server-side execution/extension keys: the server locates the cell,
        // the kernel consumes the fn reference and hooks
        DYNRT_EXPOSE | DYNRT_FN | DYNRT_ARGS | DYNRT_CONTRACT | DYNRT_HOOK | DYNRT_KERNEL
        | DYNRT_HANDLER | DYNRT_LOCATOR | DYNRT_LOCATORS | DYNRT_KERNELS | DYNRT_REGISTER
        | DYNRT_UNREGISTER | DYNRT_FNS | DYNRT_SPEC | DYNRT_ENABLED | CONTENT_CELL_ID => {
            Side::Server
        }
        // vendor extension msg_types: handled by the server hub (kernel
        // registry) or routed to the kernel (fn list) — never client-owned
        MSG_DYNRT_LIST_KERNELS_REQUEST
        | MSG_DYNRT_REGISTER_KERNEL_REQUEST
        | MSG_DYNRT_REMOVE_KERNEL_REQUEST
        | MSG_DYNRT_SET_KERNEL_ENABLED_REQUEST
        | MSG_DYNRT_LIST_FNS_REQUEST => Side::Server,
        // client-side keys: the requester sends code and renders outputs
        CONTENT_CODE | CONTENT_SILENT | CONTENT_STORE_HISTORY => Side::Client,
        _ => Side::Shared,
    }
}

// -- frame factory (moved into domain so ports don't depend on application) ----

use std::sync::atomic::{AtomicU64, Ordering};

static MSG_COUNTER: AtomicU64 = AtomicU64::new(1);

/// A fresh unique msg id (`msg-<counter>`).
pub fn next_msg_id() -> String {
    format!("msg-{}", MSG_COUNTER.fetch_add(1, Ordering::Relaxed))
}

/// Current UTC time as ISO 8601 (`YYYY-MM-DDTHH:MM:SSZ`). Std-only: unix
/// seconds → civil date via the days-from-civil algorithm (Howard Hinnant's),
/// explicit and branch-light.
pub fn iso8601_now() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    iso8601_from_unix(secs)
}

/// ISO 8601 UTC rendering of a unix timestamp.
pub fn iso8601_from_unix(secs: u64) -> String {
    let days = (secs / 86_400) as i64;
    let secs_of_day = secs % 86_400;
    let hour = secs_of_day / 3600;
    let minute = (secs_of_day % 3600) / 60;
    let second = secs_of_day % 60;
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if m <= 2 { y + 1 } else { y };
    format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}Z",
        year, m, d, hour, minute, second
    )
}

/// Build a header.
pub fn header(
    msg_id: String,
    session: &str,
    username: &str,
    msg_type: &str,
    version: &str,
) -> JupyterHeader {
    JupyterHeader {
        msg_id,
        session: session.to_string(),
        username: username.to_string(),
        date: iso8601_now(),
        msg_type: msg_type.to_string(),
        version: version.to_string(),
    }
}

/// Build a fresh REQUEST frame (no parent).
pub fn request(
    session: &str,
    msg_type: &str,
    content: EntityMap,
    channel: JupyterChannel,
) -> JupyterMessage {
    let mut msg = JupyterMessage::new(
        header(next_msg_id(), session, "client", msg_type, PROTOCOL_VERSION),
        channel,
    );
    msg.content = content;
    msg
}

/// Build an outgoing frame correlated to `parent` (reply or broadcast):
/// fresh msg id, same session/username, `parent_header` = the parent's header.
pub fn reply(
    parent: &JupyterMessage,
    channel: JupyterChannel,
    msg_type: &str,
    content: EntityMap,
) -> JupyterMessage {
    let mut msg = JupyterMessage::new(
        header(
            next_msg_id(),
            &parent.header.session,
            &parent.header.username,
            msg_type,
            PROTOCOL_VERSION,
        ),
        channel,
    );
    msg.parent_header = Some(parent.as_parent());
    msg.content = content;
    msg
}

/// Convenience: an iopub `status` frame (`{execution_state: ...}`).
pub fn status(parent: &JupyterMessage, state: &str) -> JupyterMessage {
    let mut content = EntityMap::new();
    content.insert(
        CONTENT_EXECUTION_STATE,
        dyn_rt_reflect::box_reflect(state.to_string()),
    );
    reply(parent, JupyterChannel::Iopub, MSG_STATUS, content)
}

/// Convenience: an iopub `stream` frame (`{name, text}`).
pub fn stream(parent: &JupyterMessage, name: &str, text: &str) -> JupyterMessage {
    let mut content = EntityMap::new();
    content.insert(CONTENT_NAME, dyn_rt_reflect::box_reflect(name.to_string()));
    content.insert(CONTENT_TEXT, dyn_rt_reflect::box_reflect(text.to_string()));
    reply(parent, JupyterChannel::Iopub, MSG_STREAM, content)
}

/// Convenience: an iopub `error` frame (`{ename, evalue, traceback}`).
pub fn error_msg(
    parent: &JupyterMessage,
    ename: &str,
    evalue: &str,
    traceback: Vec<String>,
) -> JupyterMessage {
    let mut content = EntityMap::new();
    content.insert(
        CONTENT_ENAME,
        dyn_rt_reflect::box_reflect(ename.to_string()),
    );
    content.insert(
        CONTENT_EVALUE,
        dyn_rt_reflect::box_reflect(evalue.to_string()),
    );
    content.insert(CONTENT_TRACEBACK, dyn_rt_reflect::box_reflect(traceback));
    reply(parent, JupyterChannel::Iopub, MSG_ERROR, content)
}
