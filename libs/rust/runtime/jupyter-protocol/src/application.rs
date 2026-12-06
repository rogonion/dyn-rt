//! jupyter-protocol application: use cases over the domain — notebook
//! validation, `execute_request` parsing, envelope construction, and the
//! default (unsigned) signer. Explicit, linear logic per ADR 0005.

use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use dyn_rt_reflect::{EntityMap, Reflect};

use super::domain::{Envelope, ExecuteRequest, Header, Notebook, PROTOCOL_VERSION, exec, nb};
use super::error::JupyterProtocolError;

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
// notebook validation (nbformat v4)
// ---------------------------------------------------------------------------

/// Validates a [`Notebook`] document against nbformat v4: `nbformat == 4`,
/// `nbformat_minor` in 0..=5, `cells` a sequence of maps whose `cell_type` is
/// code/markdown/raw, code cells carrying `outputs` + `metadata`, every cell
/// carrying an `id` string and a `metadata` map.
pub fn validate_notebook(notebook: &Notebook) -> Result<(), JupyterProtocolError> {
    let invalid = |message: String| JupyterProtocolError::InvalidNotebook { message };
    match notebook.nbformat() {
        Some(4) => {}
        other => {
            return Err(invalid(format!(
                "\"{}\" must be 4, got {other:?}",
                nb::NBFORMAT
            )));
        }
    }
    match notebook.nbformat_minor() {
        Some(minor) if (0..=5).contains(&minor) => {}
        other => {
            return Err(invalid(format!(
                "\"{}\" must be in 0..=5, got {other:?}",
                nb::NBFORMAT_MINOR
            )));
        }
    }
    let cells_value = notebook
        .map()
        .get(nb::CELLS)
        .ok_or_else(|| invalid(format!("missing \"{}\" sequence", nb::CELLS)))?;
    let seq = dyn_rt_reflect::as_sequence(cells_value)
        .ok_or_else(|| invalid(format!("\"{}\" is not a sequence", nb::CELLS)))?;
    for (index, item) in seq.reflect_iter().enumerate() {
        let cell = item
            .reflect_as_any()
            .downcast_ref::<EntityMap>()
            .ok_or_else(|| invalid(format!("cells[{index}] is not a map")))?;
        let cell_type = cell
            .get_str(nb::CELL_TYPE)
            .ok_or_else(|| invalid(format!("cells[{index}] is missing \"{}\"", nb::CELL_TYPE)))?;
        if cell_type != nb::CODE && cell_type != nb::MARKDOWN && cell_type != nb::RAW {
            return Err(invalid(format!(
                "cells[{index}] has unknown cell_type {cell_type:?}"
            )));
        }
        if cell.get_str(nb::CELL_ID).is_none() {
            return Err(invalid(format!(
                "cells[{index}] is missing \"{}\"",
                nb::CELL_ID
            )));
        }
        if cell.get(nb::METADATA).is_none() {
            return Err(invalid(format!(
                "cells[{index}] is missing \"{}\"",
                nb::METADATA
            )));
        }
        if cell_type == nb::CODE {
            match cell.get(nb::OUTPUTS) {
                None => {
                    return Err(invalid(format!(
                        "code cells[{index}] is missing \"{}\"",
                        nb::OUTPUTS
                    )));
                }
                Some(value) if dyn_rt_reflect::as_sequence(value).is_none() => {
                    return Err(invalid(format!(
                        "code cells[{index}] \"{}\" is not a sequence",
                        nb::OUTPUTS
                    )));
                }
                Some(_) => {}
            }
        }
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// default signer (in-process: envelopes are not signed)
// ---------------------------------------------------------------------------

/// The default [`EnvelopeSigner`](super::domain::EnvelopeSigner) for
/// in-process transports: empty signature, verify always succeeds. A HMAC
/// adapter for real wire transports lives in `adapters/` behind a feature.
#[derive(Debug, Clone, Copy, Default)]
pub struct UnsignedSigner;

impl super::domain::EnvelopeSigner for UnsignedSigner {
    fn signature(&self, _parts: &[&[u8]]) -> String {
        String::new()
    }

    fn verify(&self, _parts: &[&[u8]], _signature: &str) -> bool {
        true
    }
}
