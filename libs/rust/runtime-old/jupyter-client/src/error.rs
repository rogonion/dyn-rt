//! One closed error enum for the jupyter-client module (ADR 0002).

use std::fmt;

/// Errors raised by the jupyter-client module.
#[derive(Debug)]
#[non_exhaustive]
pub enum ClientError {
    /// The server side rejected the call.
    Server(String),
    /// Building or reading a protocol message failed.
    Protocol(String),
    /// No reply arrived on the channel (e.g. kernel not connected).
    NoReply { msg_type: String },
    /// An underlying adapter failed.
    Adapter(Box<dyn std::error::Error>),
}

impl fmt::Display for ClientError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ClientError::Server(msg) => write!(f, "server error: {msg}"),
            ClientError::Protocol(msg) => write!(f, "protocol error: {msg}"),
            ClientError::NoReply { msg_type } => write!(f, "no reply for {msg_type}"),
            ClientError::Adapter(err) => write!(f, "client adapter failed: {err}"),
        }
    }
}

impl std::error::Error for ClientError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            ClientError::Adapter(err) => Some(err.as_ref()),
            _ => None,
        }
    }
}

impl From<dyn_rt_jupyter_server::ServerError> for ClientError {
    fn from(err: dyn_rt_jupyter_server::ServerError) -> Self {
        ClientError::Server(err.to_string())
    }
}

impl From<dyn_rt_jupyter_protocol::JupyterProtocolError> for ClientError {
    fn from(err: dyn_rt_jupyter_protocol::JupyterProtocolError) -> Self {
        ClientError::Protocol(err.to_string())
    }
}
