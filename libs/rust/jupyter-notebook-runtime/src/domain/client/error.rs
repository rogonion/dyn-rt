//! Errors of the client face (client↔server seam): the client-side ports
//! [`ContentsClient`], [`SessionClient`], [`KernelClient`]/[`ClientChannel`].

use crate::domain::error::port_error;

port_error!(ClientError, "Errors from the client-face ports.", {
    NotFound(String) => "not found",
    Timeout(String) => "reply deadline exceeded",
    Withdrawn(String) => "request withdrawn",
    Closed(String) => "channel closed",
    SendFailed(String) => "send failed",
    Unsupported(String) => "unsupported in this client mode",
});
