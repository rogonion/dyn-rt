//! jupyter-protocol domain (ADR 0018): the Jupyter Messaging Protocol 5.4 wire
//! types and the nbformat v4 notebook as a pure-JSON `EntityMap` tree, plus the
//! module's ports. No JSON type is named here — wire (de)serialization is the
//! serde_json adapter's job (feature `serde-json`).

use std::any::type_name;
use std::fmt;

use dyn_rt_reflect::{
    EntityMap, Reflect, ReflectError, ReflectKind, ReflectRef, ReflectRefMut, ReflectSequence,
    TypeInfo, type_info,
};

use super::error::JupyterProtocolError;

/// The Jupyter Messaging Protocol version this module implements.
pub const PROTOCOL_VERSION: &str = "5.4";

// ---------------------------------------------------------------------------
// wire: channels, envelope, message
// ---------------------------------------------------------------------------

/// The five logical channels a jupyter wire connection multiplexes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Channel {
    /// Request/reply channel for kernel control messages.
    Shell,
    /// Broadcast channel for execution output and status.
    Iopub,
    /// Channel for `input()` prompts from the kernel to the client.
    Stdin,
    /// Control channel (shutdown, interrupt, kernel info) — separate from shell.
    Control,
    /// Heartbeat channel (raw echo, keeps the connection alive).
    Heartbeat,
}

impl Channel {
    /// All channels, in wire order.
    pub const ALL: [Channel; 5] = [
        Channel::Shell,
        Channel::Iopub,
        Channel::Stdin,
        Channel::Control,
        Channel::Heartbeat,
    ];

    /// The wire name of the channel.
    pub fn as_str(&self) -> &'static str {
        match self {
            Channel::Shell => "shell",
            Channel::Iopub => "iopub",
            Channel::Stdin => "stdin",
            Channel::Control => "control",
            Channel::Heartbeat => "heartbeat",
        }
    }
}

/// The message header: identity + type of a wire message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Header {
    /// Unique message id (UUID string on the wire).
    pub msg_id: String,
    /// Client session id.
    pub session: String,
    /// Username of the sender.
    pub username: String,
    /// ISO 8601 timestamp of when the message was created.
    pub date: String,
    /// The message type (see the [`msg`] vocabulary).
    pub msg_type: String,
    /// Protocol version, [`PROTOCOL_VERSION`].
    pub version: String,
}

/// The wire envelope: the parts of a jupyter message that are signed and
/// framed identically on every channel.
pub struct Envelope {
    /// This message's header.
    pub header: Header,
    /// The header of the message this one replies to (None for requests).
    pub parent_header: Option<Header>,
    /// Per-message metadata (free-form; the dyn-rt core never requires it).
    pub metadata: EntityMap,
    /// The message-type-specific content.
    pub content: Box<dyn Reflect>,
    /// Binary buffers (e.g. image payloads), sent out-of-band.
    pub buffers: Vec<Vec<u8>>,
}

impl std::fmt::Debug for Envelope {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Envelope")
            .field("header", &self.header)
            .field("parent_header", &self.parent_header)
            .field("metadata", &self.metadata)
            .field("content", &self.content.reflect_stable_string())
            .field("buffers", &self.buffers.len())
            .finish()
    }
}

impl Clone for Envelope {
    fn clone(&self) -> Self {
        Envelope {
            header: self.header.clone(),
            parent_header: self.parent_header.clone(),
            metadata: self.metadata.clone(),
            content: self.content.reflect_clone(),
            buffers: self.buffers.clone(),
        }
    }
}

/// A full wire message: an envelope tagged with the channel it travels on.
pub struct Message {
    /// The envelope.
    pub envelope: Envelope,
    /// The channel this message was sent/received on.
    pub channel: Channel,
}

impl std::fmt::Debug for Message {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Message")
            .field("channel", &self.channel)
            .field("envelope", &self.envelope)
            .finish()
    }
}

impl Clone for Message {
    fn clone(&self) -> Self {
        Message {
            envelope: self.envelope.clone(),
            channel: self.channel,
        }
    }
}

/// The `msg_type` vocabulary of the protocol (5.4).
pub mod msg {
    pub const KERNEL_INFO_REQUEST: &str = "kernel_info_request";
    pub const KERNEL_INFO_REPLY: &str = "kernel_info_reply";
    pub const EXECUTE_REQUEST: &str = "execute_request";
    pub const EXECUTE_REPLY: &str = "execute_reply";
    pub const STREAM: &str = "stream";
    pub const DISPLAY_DATA: &str = "display_data";
    pub const EXECUTE_RESULT: &str = "execute_result";
    pub const ERROR: &str = "error";
    pub const STATUS: &str = "status";
    pub const INPUT_REQUEST: &str = "input_request";
    pub const INPUT_REPLY: &str = "input_reply";
    pub const COMPLETE_REQUEST: &str = "complete_request";
    pub const COMPLETE_REPLY: &str = "complete_reply";
    pub const INSPECT_REQUEST: &str = "inspect_request";
    pub const INSPECT_REPLY: &str = "inspect_reply";
    pub const IS_COMPLETE_REQUEST: &str = "is_complete_request";
    pub const IS_COMPLETE_REPLY: &str = "is_complete_reply";
    pub const COMM_OPEN: &str = "comm_open";
    pub const COMM_MSG: &str = "comm_msg";
    pub const COMM_CLOSE: &str = "comm_close";
    pub const SHUTDOWN_REQUEST: &str = "shutdown_request";
    pub const SHUTDOWN_REPLY: &str = "shutdown_reply";
    pub const INTERRUPT_REQUEST: &str = "interrupt_request";
    pub const INTERRUPT_REPLY: &str = "interrupt_reply";
}

// ---------------------------------------------------------------------------
// nbformat v4: the notebook document as a pure-JSON EntityMap tree
// ---------------------------------------------------------------------------

/// Well-known nbformat keys.
pub mod nb {
    pub const CELLS: &str = "cells";
    pub const METADATA: &str = "metadata";
    pub const NBFORMAT: &str = "nbformat";
    pub const NBFORMAT_MINOR: &str = "nbformat_minor";
    // cell keys
    pub const CELL_ID: &str = "id";
    pub const CELL_TYPE: &str = "cell_type";
    pub const SOURCE: &str = "source";
    pub const OUTPUTS: &str = "outputs";
    pub const EXECUTION_COUNT: &str = "execution_count";
    // cell_type values
    pub const CODE: &str = "code";
    pub const MARKDOWN: &str = "markdown";
    pub const RAW: &str = "raw";
}

/// A notebook document: a pure-JSON `EntityMap` tree in nbformat v4 shape
/// (maps, sequences, strings, numbers, bools, null only — enforced by
/// construction through [`NotebookCodec::from_json`]). The server treats the
/// notebook opaquely; it never interprets cells.
#[derive(Debug, Clone)]
pub struct Notebook {
    map: EntityMap,
}

impl Notebook {
    /// Wraps an already-built map (the caller guarantees the nbformat shape;
    /// use [`crate::application::validate_notebook`] to check).
    pub fn from_map(map: EntityMap) -> Self {
        Notebook { map }
    }

    /// The underlying map.
    pub fn map(&self) -> &EntityMap {
        &self.map
    }

    /// Consumes into the underlying map.
    pub fn into_map(self) -> EntityMap {
        self.map
    }

    /// `nbformat` (major version, must be 4 when present).
    pub fn nbformat(&self) -> Option<i64> {
        self.map.get_i64(nb::NBFORMAT)
    }

    /// `nbformat_minor`.
    pub fn nbformat_minor(&self) -> Option<i64> {
        self.map.get_i64(nb::NBFORMAT_MINOR)
    }

    /// The notebook-level `metadata` map, if present.
    pub fn metadata(&self) -> Option<&EntityMap> {
        self.map
            .get(nb::METADATA)
            .and_then(|v| v.reflect_as_any().downcast_ref::<EntityMap>())
    }

    /// The `cells` sequence as cell maps, if present and well-shaped.
    pub fn cells(&self) -> Option<Vec<&EntityMap>> {
        let cells = self.map.get(nb::CELLS)?;
        let seq = dyn_rt_reflect::as_sequence(cells)?;
        let mut out = Vec::with_capacity(seq.reflect_length());
        for item in seq.reflect_iter() {
            out.push(item.reflect_as_any().downcast_ref::<EntityMap>()?);
        }
        Some(out)
    }

    /// Number of cells (0 when the `cells` key is absent or not a sequence).
    pub fn cell_count(&self) -> usize {
        self.cells().map(|c| c.len()).unwrap_or(0)
    }

    /// The i-th cell map.
    pub fn cell(&self, index: usize) -> Option<&EntityMap> {
        self.cells().and_then(|c| c.get(index).copied())
    }
}

/// A JSON array as a reflect sequence of boxed values — part of the pure-JSON
/// tree vocabulary next to [`EntityMap`]. Unlike `Vec<Box<dyn Reflect>>`
/// (whose `reflect_clone` would need a concrete element type to downcast to),
/// `JsonSeq` clones element-wise, so pure-JSON trees are always cloneable.
#[derive(Default)]
pub struct JsonSeq(pub Vec<Box<dyn Reflect>>);

impl JsonSeq {
    /// An empty array.
    pub fn new() -> Self {
        JsonSeq(Vec::new())
    }

    /// Appends an element.
    pub fn push(&mut self, value: Box<dyn Reflect>) {
        self.0.push(value);
    }

    /// The element at `index`.
    pub fn get(&self, index: usize) -> Option<&dyn Reflect> {
        self.0.get(index).map(|v| v.as_ref())
    }

    /// Number of elements.
    pub fn len(&self) -> usize {
        self.0.len()
    }

    /// Whether the array is empty.
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Iterates the elements.
    pub fn iter(&self) -> impl Iterator<Item = &dyn Reflect> {
        self.0.iter().map(|v| v.as_ref())
    }

    /// Consumes into the element vec.
    pub fn into_vec(self) -> Vec<Box<dyn Reflect>> {
        self.0
    }
}

impl Clone for JsonSeq {
    fn clone(&self) -> Self {
        JsonSeq(self.0.iter().map(|v| v.reflect_clone()).collect())
    }
}

impl fmt::Debug for JsonSeq {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_list()
            .entries(self.0.iter().map(|v| v.reflect_type_name()))
            .finish()
    }
}

impl Reflect for JsonSeq {
    fn reflect_type_name(&self) -> &'static str {
        "dyn_rt_jupyter_protocol::JsonSeq"
    }

    fn reflect_stable_string(&self) -> String {
        dyn_rt_reflect::stable_string(self)
    }

    fn reflect_ref(&self) -> ReflectRef<'_> {
        ReflectRef::Sequence(self)
    }

    fn reflect_ref_mut(&mut self) -> ReflectRefMut<'_> {
        ReflectRefMut::Sequence(self)
    }

    fn reflect_clone(&self) -> Box<dyn Reflect> {
        Box::new(self.clone())
    }

    fn reflect_apply(&mut self, value: &dyn Reflect) -> Result<(), ReflectError> {
        let source = value
            .reflect_as_any()
            .downcast_ref::<JsonSeq>()
            .ok_or_else(|| ReflectError::ShapeMismatch {
                operation: "reflect_apply",
                target: type_name::<JsonSeq>().to_string(),
                source: value.reflect_type_name().to_string(),
            })?;
        self.0 = source.0.iter().map(|v| v.reflect_clone()).collect();
        Ok(())
    }

    fn reflect_as_any(&self) -> &dyn std::any::Any {
        self
    }

    fn reflect_as_any_mut(&mut self) -> &mut dyn std::any::Any {
        self
    }

    fn reflect_into_any(self: Box<Self>) -> Box<dyn std::any::Any> {
        self
    }

    fn reflect_kind() -> ReflectKind {
        ReflectKind::Sequence
    }
}

impl ReflectSequence for JsonSeq {
    fn reflect_get(&self, index: usize) -> Option<&dyn Reflect> {
        self.get(index)
    }

    fn reflect_length(&self) -> usize {
        self.len()
    }

    fn reflect_set_index(
        &mut self,
        index: usize,
        value: Box<dyn Reflect>,
    ) -> Result<(), ReflectError> {
        match self.0.get_mut(index) {
            Some(slot) => {
                *slot = value;
                Ok(())
            }
            None => Err(ReflectError::IndexOutOfBounds {
                index,
                length: self.0.len(),
                type_name: type_name::<JsonSeq>().to_string(),
            }),
        }
    }

    fn reflect_push(&mut self, value: Box<dyn Reflect>) -> Result<(), ReflectError> {
        self.push(value);
        Ok(())
    }

    fn reflect_delete_index(&mut self, index: usize) -> Result<(), ReflectError> {
        if index >= self.0.len() {
            return Err(ReflectError::IndexOutOfBounds {
                index,
                length: self.0.len(),
                type_name: type_name::<JsonSeq>().to_string(),
            });
        }
        self.0.remove(index);
        Ok(())
    }

    fn reflect_iter<'a>(&'a self) -> Box<dyn Iterator<Item = &'a dyn Reflect> + 'a> {
        Box::new(self.iter())
    }

    fn reflect_element_type_info(&self) -> &'static TypeInfo {
        type_info::<Box<dyn Reflect>>()
    }
}

// ---------------------------------------------------------------------------
// execute_request content: code + cell_id + flags — nothing else reaches a kernel
// ---------------------------------------------------------------------------

/// Well-known `execute_request` content keys (protocol 5.4).
pub mod exec {
    pub const CODE: &str = "code";
    pub const CELL_ID: &str = "cell_id";
    pub const SILENT: &str = "silent";
    pub const STORE_HISTORY: &str = "store_history";
    pub const USER_EXPRESSIONS: &str = "user_expressions";
    pub const ALLOW_STDIN: &str = "allow_stdin";
    pub const STOP_ON_ERROR: &str = "stop_on_error";
}

/// The parsed `execute_request` content — the kernel's complete input: the
/// code string, the cell id, and the execution flags. See
/// [`crate::application::parse_execute_request`].
#[derive(Debug, Clone)]
pub struct ExecuteRequest {
    /// The code to execute (for a dyn-rt kernel: markdown carrying directives).
    pub code: String,
    /// The standardized cell id (5.4); `None` for ad-hoc code.
    pub cell_id: Option<String>,
    /// Execute without broadcasting on iopub.
    pub silent: bool,
    /// Record in the notebook's execution history.
    pub store_history: bool,
    /// `user_expressions` map (client-side evaluated expressions).
    pub user_expressions: EntityMap,
    /// Allow the kernel to prompt on the stdin channel.
    pub allow_stdin: bool,
    /// Stop execution of queued cells on error.
    pub stop_on_error: bool,
}

// ---------------------------------------------------------------------------
// ports
// ---------------------------------------------------------------------------

/// PORT: notebook document <-> JSON text (nbformat `.ipynb` files). The domain
/// type is the pure-JSON `EntityMap` tree; the adapter owns the actual JSON
/// representation (serde_json behind the `serde-json` feature).
pub trait NotebookCodec {
    /// Parses `.ipynb` JSON text into a [`Notebook`] (pure-JSON tree only).
    // `from_*` on &self is deliberate: this is a codec instance method, not a
    // From-style constructor (user-named API).
    #[allow(clippy::wrong_self_convention)]
    fn from_json(&self, text: &str) -> Result<Notebook, JupyterProtocolError>;

    /// Serializes a [`Notebook`] back to `.ipynb` JSON text.
    fn to_json(&self, notebook: &Notebook) -> Result<String, JupyterProtocolError>;
}

/// PORT: signs/verifies wire envelopes (HMAC on the wire; the in-process
/// default is [`crate::application::UnsignedSigner`]).
pub trait EnvelopeSigner {
    /// Computes the signature over the serialized envelope parts
    /// (header, parent_header, metadata, content, buffers).
    fn signature(&self, parts: &[&[u8]]) -> String;

    /// Verifies a signature over the serialized envelope parts.
    fn verify(&self, parts: &[&[u8]], signature: &str) -> bool;
}
