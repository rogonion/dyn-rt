//! One closed error enum for the jupyter-protocol module (ADR 0002).

use std::fmt;

/// Errors raised by the jupyter-protocol module.
#[derive(Debug)]
#[non_exhaustive]
pub enum JupyterProtocolError {
    /// (De)serializing a notebook or envelope to/from its wire form failed.
    Codec { message: String },
    /// The notebook document is not a valid nbformat v4 tree.
    InvalidNotebook { message: String },
    /// The envelope is missing a required field or has a bad shape.
    InvalidEnvelope { message: String },
    /// A `msg_type` outside the known vocabulary was dispatched.
    UnknownMessageType { msg_type: String },
    /// An underlying adapter failed.
    Adapter(Box<dyn std::error::Error>),
}

impl fmt::Display for JupyterProtocolError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            JupyterProtocolError::Codec { message } => write!(f, "jupyter codec failed: {message}"),
            JupyterProtocolError::InvalidNotebook { message } => {
                write!(f, "invalid notebook document: {message}")
            }
            JupyterProtocolError::InvalidEnvelope { message } => {
                write!(f, "invalid envelope: {message}")
            }
            JupyterProtocolError::UnknownMessageType { msg_type } => {
                write!(f, "unknown jupyter msg_type: {msg_type}")
            }
            JupyterProtocolError::Adapter(err) => write!(f, "jupyter adapter failed: {err}"),
        }
    }
}

impl std::error::Error for JupyterProtocolError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            JupyterProtocolError::Adapter(err) => Some(err.as_ref()),
            _ => None,
        }
    }
}

impl Clone for JupyterProtocolError {
    fn clone(&self) -> Self {
        match self {
            JupyterProtocolError::Codec { message } => JupyterProtocolError::Codec {
                message: message.clone(),
            },
            JupyterProtocolError::InvalidNotebook { message } => {
                JupyterProtocolError::InvalidNotebook {
                    message: message.clone(),
                }
            }
            JupyterProtocolError::InvalidEnvelope { message } => {
                JupyterProtocolError::InvalidEnvelope {
                    message: message.clone(),
                }
            }
            JupyterProtocolError::UnknownMessageType { msg_type } => {
                JupyterProtocolError::UnknownMessageType {
                    msg_type: msg_type.clone(),
                }
            }
            // boxed errors are not cloneable; re-wrap the display text
            JupyterProtocolError::Adapter(err) => {
                JupyterProtocolError::Adapter(err.to_string().into())
            }
        }
    }
}
