//! jupyter-protocol domain, server side (ADR 0018): the Jupyter Messaging
//! Protocol 5.4 wire types — [`Channel`], [`Header`], [`Envelope`], [`Message`],
//! the [`msg`] vocabulary — the `execute_request` content view
//! ([`ExecuteRequest`]: a kernel receives only code + cell_id + flags), and the
//! [`EnvelopeSigner`] port. No JSON type is named here; wire (de)serialization
//! is an adapters concern.

use dyn_rt_reflect::{EntityMap, Reflect};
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

/// default is [`crate::application::UnsignedSigner`]).
pub trait EnvelopeSigner {
    /// Computes the signature over the serialized envelope parts
    /// (header, parent_header, metadata, content, buffers).
    fn signature(&self, parts: &[&[u8]]) -> String;

    /// Verifies a signature over the serialized envelope parts.
    fn verify(&self, parts: &[&[u8]], signature: &str) -> bool;
}
