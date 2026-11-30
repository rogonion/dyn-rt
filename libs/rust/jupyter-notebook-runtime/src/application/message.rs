//! Message/header factory (ADR 0017): builds outgoing frames with
//! `parent_header` correlation, ISO 8601 dates and unique msg ids — all
//! std-only (no uuid/chrono: ids come from a process-local counter, dates from
//! a hand-rolled civil-from-days conversion).

use std::sync::atomic::{AtomicU64, Ordering};

use dyn_rt_reflect::{EntityMap, box_reflect};

use crate::domain::wire::{JupyterChannel, JupyterHeader, JupyterMessage, PROTOCOL_VERSION};

static MSG_COUNTER: AtomicU64 = AtomicU64::new(1);

/// A fresh unique msg id (`msg-<counter>`).
pub fn next_msg_id() -> String {
    format!("msg-{}", MSG_COUNTER.fetch_add(1, Ordering::Relaxed))
}

/// Current UTC time as ISO 8601 (`YYYY-MM-DDTHH:MM:SSZ`). Std-only: unix
/// seconds → civil date via the days-from-civil algorithm (Howard Hinnant's),
/// explicit and branch-light.
pub fn iso8601_now() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    iso8601_from_unix(secs)
}

/// ISO 8601 UTC rendering of a unix timestamp.
pub fn iso8601_from_unix(secs: u64) -> String {
    let days = (secs / 86_400) as i64;
    let secs_of_day = secs % 86_400;
    let hour = secs_of_day / 3600;
    let minute = (secs_of_day % 3600) / 60;
    let second = secs_of_day % 60;
    // days since 1970-01-01 → civil date (Hinnant's days_from_civil inverse)
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64; // [0, 146096]
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365; // [0, 399]
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100); // [0, 365]
    let mp = (5 * doy + 2) / 153; // [0, 11]
    let d = doy - (153 * mp + 2) / 5 + 1; // [1, 31]
    let m = if mp < 10 { mp + 3 } else { mp - 9 }; // [1, 12]
    let year = if m <= 2 { y + 1 } else { y };
    format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}Z",
        year, m, d, hour, minute, second
    )
}

/// Build a header.
pub fn header(
    msg_id: String,
    session: &str,
    username: &str,
    msg_type: &str,
    version: &str,
) -> JupyterHeader {
    JupyterHeader {
        msg_id,
        session: session.to_string(),
        username: username.to_string(),
        date: iso8601_now(),
        msg_type: msg_type.to_string(),
        version: version.to_string(),
    }
}

/// Build a fresh REQUEST frame (no parent).
pub fn request(
    session: &str,
    msg_type: &str,
    content: EntityMap,
    channel: JupyterChannel,
) -> JupyterMessage {
    let mut msg = JupyterMessage::new(
        header(next_msg_id(), session, "client", msg_type, PROTOCOL_VERSION),
        channel,
    );
    msg.content = content;
    msg
}

/// Build an outgoing frame correlated to `parent` (reply or broadcast):
/// fresh msg id, same session/username, `parent_header` = the parent's header.
pub fn reply(
    parent: &JupyterMessage,
    channel: JupyterChannel,
    msg_type: &str,
    content: EntityMap,
) -> JupyterMessage {
    let mut msg = JupyterMessage::new(
        header(
            next_msg_id(),
            &parent.header.session,
            &parent.header.username,
            msg_type,
            PROTOCOL_VERSION,
        ),
        channel,
    );
    msg.parent_header = Some(parent.as_parent());
    msg.content = content;
    msg
}

/// Convenience: an iopub `status` frame (`{execution_state: ...}`).
pub fn status(parent: &JupyterMessage, state: &str) -> JupyterMessage {
    let mut content = EntityMap::new();
    content.insert(
        crate::domain::wire::CONTENT_EXECUTION_STATE,
        box_reflect(state.to_string()),
    );
    reply(
        parent,
        JupyterChannel::Iopub,
        crate::domain::wire::MSG_STATUS,
        content,
    )
}

/// Convenience: an iopub `stream` frame (`{name, text}`).
pub fn stream(parent: &JupyterMessage, name: &str, text: &str) -> JupyterMessage {
    let mut content = EntityMap::new();
    content.insert(
        crate::domain::wire::CONTENT_NAME,
        box_reflect(name.to_string()),
    );
    content.insert(
        crate::domain::wire::CONTENT_TEXT,
        box_reflect(text.to_string()),
    );
    reply(
        parent,
        JupyterChannel::Iopub,
        crate::domain::wire::MSG_STREAM,
        content,
    )
}

/// Convenience: an iopub `error` frame (`{ename, evalue, traceback}`).
pub fn error_msg(
    parent: &JupyterMessage,
    ename: &str,
    evalue: &str,
    traceback: Vec<String>,
) -> JupyterMessage {
    let mut content = EntityMap::new();
    content.insert(
        crate::domain::wire::CONTENT_ENAME,
        box_reflect(ename.to_string()),
    );
    content.insert(
        crate::domain::wire::CONTENT_EVALUE,
        box_reflect(evalue.to_string()),
    );
    content.insert(
        crate::domain::wire::CONTENT_TRACEBACK,
        box_reflect(traceback),
    );
    reply(
        parent,
        JupyterChannel::Iopub,
        crate::domain::wire::MSG_ERROR,
        content,
    )
}
