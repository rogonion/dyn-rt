//! Application logic for the vendor protocol extensions (ADR 0018
//! `domain::extensions`): recognizing extension frames and dispatching them
//! to the registered [`ServerExtension`]s, plus the `KernelSpec` ↔ entity
//! conversions used by the kernel-registry frames. A server adapter calls
//! [`dispatch_extension`] BEFORE forwarding a shell/control frame to a kernel;
//! the first extension returning `Some(reply)` wins.

pub mod kernel_registry;

pub use kernel_registry::{spec_from_entity, spec_to_entity};

use std::rc::Rc;

use crate::domain::extensions::{ServerExtension, ServerExtensionError};
use crate::domain::models::ExecutionContext;
use crate::domain::wire::{
    JupyterMessage, MSG_DYNRT_LIST_FNS_REQUEST, MSG_DYNRT_LIST_KERNELS_REQUEST,
    MSG_DYNRT_REGISTER_KERNEL_REQUEST, MSG_DYNRT_REMOVE_KERNEL_REQUEST,
    MSG_DYNRT_SET_KERNEL_ENABLED_REQUEST,
};

/// Whether `msg_type` is a vendor extension request (the `dynrt.*` namespace
/// — never part of the base protocol, so vanilla clients never send them).
pub fn is_extension_request(msg_type: &str) -> bool {
    matches!(
        msg_type,
        MSG_DYNRT_LIST_KERNELS_REQUEST
            | MSG_DYNRT_REGISTER_KERNEL_REQUEST
            | MSG_DYNRT_REMOVE_KERNEL_REQUEST
            | MSG_DYNRT_SET_KERNEL_ENABLED_REQUEST
            | MSG_DYNRT_LIST_FNS_REQUEST
    )
}

/// Offer one incoming shell/control frame to each registered extension in
/// order; returns the first extension's reply frame (`None` when no extension
/// handles the msg_type — the frame then goes to the kernel as usual).
pub async fn dispatch_extension(
    extensions: &[Rc<dyn ServerExtension>],
    msg: &JupyterMessage,
    ctx: &ExecutionContext,
) -> Result<Option<JupyterMessage>, ServerExtensionError> {
    if !is_extension_request(&msg.header.msg_type) {
        return Ok(None);
    }
    for extension in extensions {
        if let Some(reply) = extension.handle(msg, ctx).await? {
            return Ok(Some(reply));
        }
    }
    Ok(None)
}
