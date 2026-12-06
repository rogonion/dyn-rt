//! jupyter-protocol application, server side: message ids/dates/headers,
//! envelope reply construction, `execute_request` parsing, and the default
//! unsigned signer. Explicit, linear logic per ADR 0005.

use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use dyn_rt_reflect::{EntityMap, Reflect};

use crate::domain::{Envelope, EnvelopeSigner, ExecuteRequest, Header, PROTOCOL_VERSION, exec};
use crate::error::JupyterProtocolError;

// ---------------------------------------------------------------------------
// ids, dates, headers
// ---------------------------------------------------------------------------

static MSG_COUNTER: AtomicU64 = AtomicU64::new(0);

/// Generates a unique message id for the in-process transport. Wire adapters
/// may substitute UUIDs; uniqueness is the only contract.
pub fn new_msg_id() -> String {
    let n = MSG_COUNTER.fetch_add(1, Ordering::Relaxed);
    format!("msg-{n:016x}")
}

/// Current time as an ISO 8601 / RFC 3339 UTC timestamp (no chrono in the
/// domain; civil-from-days conversion is the standard explicit algorithm).
pub fn system_date_iso8601() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let days = (secs / 86_400) as i64;
    let secs_of_day = secs % 86_400;
    let hour = secs_of_day / 3_600;
    let min = (secs_of_day % 3_600) / 60;
    let sec = secs_of_day % 60;
    let (y, m, d) = civil_from_days(days);
    format!("{y:04}-{m:02}-{d:02}T{hour:02}:{min:02}:{sec:02}Z")
}

/// Days since 1970-01-01 -> (year, month, day), proleptic Gregorian.
fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64; // day of era, [0, 146096]
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365; // year of era, [0, 399]
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100); // day of year, [0, 365]
    let mp = (5 * doy + 2) / 153; // month index, [0, 11]
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32; // day, [1, 31]
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32; // month, [1, 12]
    (if m <= 2 { y + 1 } else { y }, m, d)
}

/// Builds a fresh request header for `msg_type` in `session`.
pub fn new_header(msg_type: &str, session: &str, username: &str) -> Header {
    Header {
        msg_id: new_msg_id(),
        session: session.to_string(),
        username: username.to_string(),
        date: system_date_iso8601(),
        msg_type: msg_type.to_string(),
        version: PROTOCOL_VERSION.to_string(),
    }
}

/// Builds a reply envelope to `parent`: same session, `parent_header` set to
/// the parent's header, fresh msg id, empty metadata/buffers.
pub fn reply_envelope(parent: &Envelope, msg_type: &str, content: Box<dyn Reflect>) -> Envelope {
    Envelope {
        header: Header {
            msg_id: new_msg_id(),
            session: parent.header.session.clone(),
            username: parent.header.username.clone(),
            date: system_date_iso8601(),
            msg_type: msg_type.to_string(),
            version: PROTOCOL_VERSION.to_string(),
        },
        parent_header: Some(parent.header.clone()),
        metadata: EntityMap::new(),
        content,
        buffers: Vec::new(),
    }
}

// ---------------------------------------------------------------------------
// execute_request: the kernel's complete input is code + cell_id + flags
// ---------------------------------------------------------------------------

/// Builds a shell `execute_request` message (the inverse of
/// [`parse_execute_request`]) — the one request type clients send to run a cell.
pub fn execute_request(
    code: &str,
    cell_id: &str,
    session: &str,
    username: &str,
) -> crate::domain::Message {
    use crate::domain::{Channel, Envelope, exec};
    let content = dyn_rt_reflect::entity_map! {
        exec::CODE => code.to_string(),
        exec::CELL_ID => cell_id.to_string(),
        exec::SILENT => false,
        exec::STORE_HISTORY => true,
        exec::USER_EXPRESSIONS => EntityMap::new(),
        exec::ALLOW_STDIN => true,
        exec::STOP_ON_ERROR => true,
    };
    crate::domain::Message {
        envelope: Envelope {
            header: new_header(crate::domain::msg::EXECUTE_REQUEST, session, username),
            parent_header: None,
            metadata: EntityMap::new(),
            content: dyn_rt_reflect::box_reflect(content),
            buffers: Vec::new(),
        },
        channel: Channel::Shell,
    }
}

/// Builds a shell `kernel_info_request` message.
pub fn kernel_info_request(session: &str, username: &str) -> crate::domain::Message {
    use crate::domain::{Channel, Envelope};
    crate::domain::Message {
        envelope: Envelope {
            header: new_header(crate::domain::msg::KERNEL_INFO_REQUEST, session, username),
            parent_header: None,
            metadata: EntityMap::new(),
            content: dyn_rt_reflect::box_reflect(EntityMap::new()),
            buffers: Vec::new(),
        },
        channel: Channel::Shell,
    }
}

/// Parses an `execute_request` content map into an [`ExecuteRequest`].
/// Protocol defaults: `silent=false`, `store_history=true`, `allow_stdin=true`,
/// `stop_on_error=true`, `user_expressions={}`; `cell_id` is optional (5.4).
pub fn parse_execute_request(content: &EntityMap) -> Result<ExecuteRequest, JupyterProtocolError> {
    let code = content
        .get_str(exec::CODE)
        .ok_or_else(|| JupyterProtocolError::InvalidEnvelope {
            message: format!(
                "execute_request content is missing the \"{}\" string",
                exec::CODE
            ),
        })?
        .to_string();
    let cell_id = content.get_str(exec::CELL_ID).map(|s| s.to_string());
    let silent = bool_prop(content, exec::SILENT, false);
    let store_history = bool_prop(content, exec::STORE_HISTORY, true);
    let allow_stdin = bool_prop(content, exec::ALLOW_STDIN, true);
    let stop_on_error = bool_prop(content, exec::STOP_ON_ERROR, true);
    let user_expressions = content
        .get(exec::USER_EXPRESSIONS)
        .and_then(|v| v.reflect_as_any().downcast_ref::<EntityMap>().cloned())
        .unwrap_or_default();
    Ok(ExecuteRequest {
        code,
        cell_id,
        silent,
        store_history,
        user_expressions,
        allow_stdin,
        stop_on_error,
    })
}

fn bool_prop(map: &EntityMap, key: &str, default: bool) -> bool {
    map.get(key)
        .and_then(|v| v.reflect_scalar_bool())
        .unwrap_or(default)
}

// ---------------------------------------------------------------------------
// default signer (in-process: envelopes are not signed)
// ---------------------------------------------------------------------------

/// The default [`EnvelopeSigner`] for in-process transports: empty signature,
/// verify always succeeds. A HMAC adapter for real wire transports lives in
/// `adapters/` behind a feature.
#[derive(Debug, Clone, Copy, Default)]
pub struct UnsignedSigner;

impl EnvelopeSigner for UnsignedSigner {
    fn signature(&self, _parts: &[&[u8]]) -> String {
        String::new()
    }

    fn verify(&self, _parts: &[&[u8]], _signature: &str) -> bool {
        true
    }
}
