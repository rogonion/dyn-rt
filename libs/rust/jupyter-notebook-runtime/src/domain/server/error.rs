//! Errors of the server hub (client↔server seam + server-owned storage and
//! lifecycle): [`KernelManager`], [`ChannelConnection`], [`ContentsService`],
//! [`SessionManager`].

use crate::domain::error::port_error;

port_error!(KernelManagerError, "Errors from the KernelManager / ChannelConnection ports (server hub).", {
    NotFound(String) => "kernel not found",
    AlreadyExists(String) => "kernel already exists",
    Closed(String) => "channel connection closed",
});

port_error!(ContentsError, "Errors from the ContentsService port (server hub).", {
    NotFound(String) => "path not found",
    AlreadyExists(String) => "path already exists",
    InvalidContent(String) => "invalid content",
    CheckpointNotFound(String) => "checkpoint not found",
});

port_error!(SessionError, "Errors from the SessionManager port (server hub).", {
    NotFound(String) => "session not found",
    AlreadyExists(String) => "session already exists",
});
