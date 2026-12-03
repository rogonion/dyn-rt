//! Errors of the vendor extension ports (ADR 0018 `domain::extensions`):
//! [`ServerExtension`] (the acceptance mechanism), [`KernelRegistryProvider`]
//! (server-level kernel registry), [`FnRegistry`] (kernel-level fn registry).

use crate::domain::error::port_error;

port_error!(ServerExtensionError, "Errors from a ServerExtension (vendor protocol extension dispatch).", {
    UnknownMessage(String) => "extension does not handle this message type",
    NotFound(String) => "not found",
    Disabled(String) => "disabled",
});

port_error!(KernelRegistryError, "Errors from the KernelRegistryProvider port (server-level dynamic kernel registry).", {
    KernelExists(String) => "kernel already registered",
    KernelNotFound(String) => "kernel not registered",
    KernelDisabled(String) => "kernel is disabled",
});

port_error!(FnRegistryError, "Errors from the FnRegistry port (kernel-level fn registry).", {
    FnExists(String) => "fn slug already registered",
    FnNotFound(String) => "fn slug not registered",
    MissingArg(String) => "missing required arg",
    HandlerFailed(String) => "fn handler failed",
});
