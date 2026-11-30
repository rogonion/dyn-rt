//! Error vocabulary for the jupyter-notebook-runtime module (ADR 0002/0017). Each
//! port owns a BASE error enum marked `#[non_exhaustive]` with mechanical
//! variants; adapters extend them through the `Adapter(Box<dyn Error>)` variant
//! (chained via `Error::source()`). No thiserror/anyhow.

use std::fmt;

macro_rules! port_error {
    ($name:ident, $doc:literal, { $($variant:ident($inner:ty) => $text:literal),* $(,)? }) => {
        #[doc = $doc]
        #[non_exhaustive]
        #[derive(Debug)]
        pub enum $name {
            $(
                #[doc = concat!("`", stringify!($variant), "`.")]
                $variant($inner),
            )*
            /// Adapter-defined failure, boxed; downcast via `Error::source()`.
            Adapter(Box<dyn std::error::Error>),
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                match self {
                    $($name::$variant(inner) => write!(f, concat!($text, ": {}"), inner),)*
                    $name::Adapter(inner) => write!(f, "adapter error: {}", inner),
                }
            }
        }

        impl std::error::Error for $name {
            fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
                match self {
                    $name::Adapter(inner) => Some(inner.as_ref()),
                    _ => None,
                }
            }
        }
    };
}

port_error!(KernelBackendError, "Errors from the [`KernelBackend`](crate::domain::ports::KernelBackend) port.", {
    NotFound(String) => "backend not found",
    UnsupportedMessage(String) => "unsupported message type",
    ExecutionFailed(String) => "execution failed",
    ShutdownFailed(String) => "shutdown failed",
});

port_error!(ProvisionerError, "Errors from the [`KernelProvisioner`](crate::domain::ports::KernelProvisioner) port.", {
    UnknownKernel(String) => "unknown kernel name",
    LaunchFailed(String) => "kernel launch failed",
});

port_error!(KernelManagerError, "Errors from the [`KernelManager`](crate::domain::ports::KernelManager) / [`ChannelConnection`](crate::domain::ports::ChannelConnection) ports.", {
    NotFound(String) => "kernel not found",
    AlreadyExists(String) => "kernel already exists",
    Closed(String) => "channel connection closed",
});

port_error!(ContentsError, "Errors from the [`ContentsService`](crate::domain::ports::ContentsService) port.", {
    NotFound(String) => "path not found",
    AlreadyExists(String) => "path already exists",
    InvalidContent(String) => "invalid content",
    CheckpointNotFound(String) => "checkpoint not found",
});

port_error!(SessionError, "Errors from the [`SessionManager`](crate::domain::ports::SessionManager) port.", {
    NotFound(String) => "session not found",
    AlreadyExists(String) => "session already exists",
});
