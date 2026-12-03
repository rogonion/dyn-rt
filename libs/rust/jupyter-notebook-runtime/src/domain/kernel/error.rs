//! Errors of the kernel face (server↔kernel seam): the [`KernelBackend`] and
//! [`KernelProvisioner`] ports. (The absorbed execution core's error enums are
//! deleted with it — ADR 0018 amendment 3.)

use crate::domain::error::port_error;

port_error!(KernelBackendError, "Errors from the KernelBackend port (kernel face).", {
    NotFound(String) => "backend not found",
    UnsupportedMessage(String) => "unsupported message type",
    ExecutionFailed(String) => "execution failed",
    ShutdownFailed(String) => "shutdown failed",
});

port_error!(ProvisionerError, "Errors from the KernelProvisioner port (kernel face).", {
    UnknownKernel(String) => "unknown kernel name",
    LaunchFailed(String) => "kernel launch failed",
});
