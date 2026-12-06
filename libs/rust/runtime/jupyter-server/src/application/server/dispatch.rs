//! Message dispatch helpers (ADR 0019): builds the protocol-conformant
//! status/reply envelopes around a kernel's reply. The flow for an
//! `execute_request` is: `status:busy` (iopub) → kernel outputs (iopub) →
//! `status:idle` (iopub) → `execute_reply` (shell), all with the request as
//! parent header (handled in `DefaultKernelManager::dispatch`).

use dyn_rt_jupyter_protocol::application::reply_envelope;
use dyn_rt_jupyter_protocol::domain::{Channel, Message, msg};
use dyn_rt_reflect::{EntityMap, box_reflect, entity_map};

/// Builds an iopub `status` message parented to `request`.
pub fn status_message(request: &Message, execution_state: &str) -> Message {
    let content = entity_map! {
        "execution_state" => execution_state.to_string(),
    };
    Message {
        envelope: reply_envelope(&request.envelope, msg::STATUS, box_reflect(content)),
        channel: Channel::Iopub,
    }
}

/// Builds a shell `kernel_info_reply` for `request` from the kernel's info.
pub fn kernel_info_reply(request: &Message, info: &crate::domain::server::KernelInfo) -> Message {
    let language = entity_map! {
        "name" => info.language_info.name.clone(),
        "version" => info.language_info.version.clone(),
        "mimetype" => info.language_info.mimetype.clone(),
        "file_extension" => info.language_info.file_extension.clone(),
    };
    let content = entity_map! {
        "status" => "ok".to_string(),
        "protocol_version" => info.protocol_version.clone(),
        "implementation" => info.implementation.clone(),
        "language_info" => language,
        "banner" => info.banner.clone(),
    };
    Message {
        envelope: reply_envelope(
            &request.envelope,
            msg::KERNEL_INFO_REPLY,
            box_reflect(content),
        ),
        channel: Channel::Shell,
    }
}

/// Builds the shell reply envelope for a request with arbitrary content
/// (used for `execute_reply`, `shutdown_reply`, …).
pub fn shell_reply(request: &Message, msg_type: &str, content: EntityMap) -> Message {
    Message {
        envelope: reply_envelope(&request.envelope, msg_type, box_reflect(content)),
        channel: Channel::Shell,
    }
}

/// Parses the request content as an `execute_request` (code + cell_id + flags).
pub fn execute_request_of(
    request: &Message,
) -> Result<dyn_rt_jupyter_protocol::domain::ExecuteRequest, crate::error::ServerError> {
    let content = request
        .envelope
        .content
        .reflect_as_any()
        .downcast_ref::<EntityMap>()
        .ok_or_else(|| crate::error::ServerError::InvalidRequest {
            message: "execute_request content is not a map".to_string(),
        })?;
    Ok(dyn_rt_jupyter_protocol::application::parse_execute_request(
        content,
    )?)
}
