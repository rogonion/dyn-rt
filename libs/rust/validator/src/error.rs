//! One closed error enum for the validator module (ADR 0002).

use std::fmt;

/// Everything that can go wrong while driving a validation walk.
#[derive(Debug)]
#[non_exhaustive]
pub enum ValidatorError {
    /// A directive cell could not be built (typed builder / serde failure).
    CellBuild { message: String },
    /// The client/transport failed while executing a cell.
    Execute { message: String },
    /// The key-router registry lookup failed.
    Lookup { message: String },
    /// A rule executed but produced no usable verdict (no execute_result and no
    /// error broadcast).
    BadVerdict { path: String, message: String },
    /// An underlying adapter failed.
    Adapter(Box<dyn std::error::Error>),
}

impl fmt::Display for ValidatorError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ValidatorError::CellBuild { message } => write!(f, "cell build error: {message}"),
            ValidatorError::Execute { message } => write!(f, "execute error: {message}"),
            ValidatorError::Lookup { message } => write!(f, "lookup error: {message}"),
            ValidatorError::BadVerdict { path, message } => {
                write!(f, "no usable verdict at {path}: {message}")
            }
            ValidatorError::Adapter(err) => write!(f, "validator adapter failed: {err}"),
        }
    }
}

impl std::error::Error for ValidatorError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            ValidatorError::Adapter(err) => Some(err.as_ref()),
            _ => None,
        }
    }
}

impl From<dyn_rt_jupyter_client::error::ClientError> for ValidatorError {
    fn from(err: dyn_rt_jupyter_client::error::ClientError) -> Self {
        ValidatorError::Execute {
            message: err.to_string(),
        }
    }
}

impl From<dyn_rt_key_router_kernel::error::KeyRouterError> for ValidatorError {
    fn from(err: dyn_rt_key_router_kernel::error::KeyRouterError) -> Self {
        ValidatorError::Lookup {
            message: err.to_string(),
        }
    }
}

impl From<dyn_rt_fn_kernel::error::FnKernelError> for ValidatorError {
    fn from(err: dyn_rt_fn_kernel::error::FnKernelError) -> Self {
        ValidatorError::CellBuild {
            message: err.to_string(),
        }
    }
}
