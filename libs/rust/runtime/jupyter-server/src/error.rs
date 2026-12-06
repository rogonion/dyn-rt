//! One closed error enum for the jupyter-server module (ADR 0002).

use std::fmt;

/// Errors raised by the jupyter-server module.
#[derive(Debug)]
#[non_exhaustive]
pub enum ServerError {
    /// A kernel/kernel-spec name is unknown to the provisioner.
    UnknownKernel { name: String },
    /// No kernel or session exists with the given id.
    NotFound { what: &'static str, id: String },
    /// A contents path does not exist / is a directory where a file was expected.
    Contents { message: String },
    /// The kernel backend rejected or failed a request.
    Kernel { message: String },
    /// The request envelope was invalid for the operation.
    InvalidRequest { message: String },
    /// An underlying adapter failed.
    Adapter(Box<dyn std::error::Error>),
}

impl fmt::Display for ServerError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ServerError::UnknownKernel { name } => write!(f, "unknown kernel: {name}"),
            ServerError::NotFound { what, id } => write!(f, "{what} not found: {id}"),
            ServerError::Contents { message } => write!(f, "contents error: {message}"),
            ServerError::Kernel { message } => write!(f, "kernel error: {message}"),
            ServerError::InvalidRequest { message } => write!(f, "invalid request: {message}"),
            ServerError::Adapter(err) => write!(f, "server adapter failed: {err}"),
        }
    }
}

impl std::error::Error for ServerError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            ServerError::Adapter(err) => Some(err.as_ref()),
            _ => None,
        }
    }
}

impl Clone for ServerError {
    fn clone(&self) -> Self {
        match self {
            ServerError::UnknownKernel { name } => {
                ServerError::UnknownKernel { name: name.clone() }
            }
            ServerError::NotFound { what, id } => ServerError::NotFound {
                what,
                id: id.clone(),
            },
            ServerError::Contents { message } => ServerError::Contents {
                message: message.clone(),
            },
            ServerError::Kernel { message } => ServerError::Kernel {
                message: message.clone(),
            },
            ServerError::InvalidRequest { message } => ServerError::InvalidRequest {
                message: message.clone(),
            },
            // boxed errors are not cloneable; re-wrap the display text
            ServerError::Adapter(err) => ServerError::Adapter(err.to_string().into()),
        }
    }
}

impl From<dyn_rt_jupyter_protocol::JupyterProtocolError> for ServerError {
    fn from(err: dyn_rt_jupyter_protocol::JupyterProtocolError) -> Self {
        ServerError::Adapter(Box::new(err))
    }
}
