//! Data-driven suite for the jupyter-notebook-runtime DOMAIN wire contract
//! (ADR 0004/0009): src/domain/wire.rs — channels, headers, messages,
//! parent correlation, and the msg_type/content key constants.

#[path = "../common/mod.rs"]
mod common;

// the absorbed in-process execution core (src/domain/kernel/, was the
// notebook-runtime module's src/domain/)
mod absorbed_core;

use dyn_rt_jupyter_notebook_runtime::domain::wire::*;
use dyn_rt_reflect::entity_map;
use dyn_rt_test_support::{TestReport, new_test_title};

struct ChannelCase {
    test_title: Option<String>,
    channel: JupyterChannel,
    expected: &'static str,
}

#[test]
fn channel_cases() {
    let test_data = vec![
        ChannelCase {
            test_title: None,
            channel: JupyterChannel::Shell,
            expected: "shell",
        },
        ChannelCase {
            test_title: None,
            channel: JupyterChannel::Iopub,
            expected: "iopub",
        },
        ChannelCase {
            test_title: None,
            channel: JupyterChannel::Stdin,
            expected: "stdin",
        },
        ChannelCase {
            test_title: None,
            channel: JupyterChannel::Control,
            expected: "control",
        },
        ChannelCase {
            test_title: None,
            channel: JupyterChannel::Heartbeat,
            expected: "heartbeat",
        },
    ];
    let mut report = TestReport::new(
        "channel_cases",
        "JupyterChannel::as_str (src/domain/wire.rs)",
    );
    for case in &test_data {
        let title = new_test_title!(case.test_title);
        report.begin_case(title.clone());
        if case.channel.as_str() != case.expected {
            report.fail_case(format!(
                "expected {:?}, got {:?}",
                case.expected,
                case.channel.as_str()
            ));
        } else {
            report.pass(title.clone());
        }
    }
    report.finish();
}

struct MessageCase {
    test_title: Option<String>,
    check: fn() -> Option<String>,
}

#[test]
fn message_cases() {
    let test_data: Vec<MessageCase> = vec![
        MessageCase {
            test_title: Some(
                "JupyterMessage::new defaults to empty content/metadata, no parent, no buffers"
                    .to_string(),
            ),
            check: || {
                let header = JupyterHeader {
                    msg_id: "m1".to_string(),
                    session: "s1".to_string(),
                    username: "u".to_string(),
                    date: "2024-01-01T00:00:00Z".to_string(),
                    msg_type: MSG_EXECUTE_REQUEST.to_string(),
                    version: PROTOCOL_VERSION.to_string(),
                };
                let msg = JupyterMessage::new(header.clone(), JupyterChannel::Shell);
                if !msg.content.is_empty() || !msg.metadata.is_empty() {
                    return Some("content/metadata not empty".to_string());
                }
                if msg.parent_header.is_some() || !msg.buffers.is_empty() {
                    return Some("parent/buffers not empty".to_string());
                }
                if msg.header != header || msg.channel != JupyterChannel::Shell {
                    return Some("header/channel mismatch".to_string());
                }
                None
            },
        },
        MessageCase {
            test_title: Some("as_parent correlates replies to the request header".to_string()),
            check: || {
                let header = JupyterHeader {
                    msg_id: "m2".to_string(),
                    session: "s1".to_string(),
                    username: "u".to_string(),
                    date: "2024-01-01T00:00:00Z".to_string(),
                    msg_type: MSG_KERNEL_INFO_REQUEST.to_string(),
                    version: PROTOCOL_VERSION.to_string(),
                };
                let msg = JupyterMessage::new(header.clone(), JupyterChannel::Shell);
                let parent = msg.as_parent();
                if *parent != header {
                    return Some(format!("parent {:?} != header {:?}", parent, header));
                }
                None
            },
        },
        MessageCase {
            test_title: Some(
                "protocol version is 5.4 and the msg_type vocabulary is stable".to_string(),
            ),
            check: || {
                if PROTOCOL_VERSION != "5.4" {
                    return Some(format!("PROTOCOL_VERSION = {PROTOCOL_VERSION:?}"));
                }
                let expected = [
                    (MSG_KERNEL_INFO_REQUEST, "kernel_info_request"),
                    (MSG_EXECUTE_REQUEST, "execute_request"),
                    (MSG_EXECUTE_REPLY, "execute_reply"),
                    (MSG_STREAM, "stream"),
                    (MSG_ERROR, "error"),
                    (MSG_STATUS, "status"),
                    (MSG_SHUTDOWN_REQUEST, "shutdown_request"),
                ];
                for (constant, text) in expected {
                    if constant != text {
                        return Some(format!("{constant:?} != {text:?}"));
                    }
                }
                None
            },
        },
        MessageCase {
            test_title: Some(
                "dynrt extension namespace keys are dynrt/expose, nbformat keys metadata/cells"
                    .to_string(),
            ),
            check: || {
                if DYNRT_METADATA != "dynrt" || DYNRT_EXPOSE != "expose" {
                    return Some("dynrt keys mismatch".to_string());
                }
                if NB_METADATA != "metadata" || NB_CELLS != "cells" {
                    return Some("nbformat keys mismatch".to_string());
                }
                None
            },
        },
    ];
    let mut report = TestReport::new(
        "message_cases",
        "JupyterMessage/JupyterHeader + key constants (src/domain/wire.rs)",
    );
    for case in &test_data {
        let title = new_test_title!(case.test_title);
        report.begin_case(title.clone());
        match (case.check)() {
            None => report.pass(title.clone()),
            Some(reason) => report.fail_case(reason),
        }
    }
    report.finish();
}

// EntityMap is part of the wire payloads; keep the macro import used.
#[allow(dead_code)]
fn _unused(_: &dyn dyn_rt_reflect::Reflect) {
    let _ = entity_map! {};
}

// ---------------------------------------------------------------------------
// declared_side (src/domain/wire.rs)
// ---------------------------------------------------------------------------

struct SideCase {
    test_title: Option<String>,
    key: &'static str,
    expected: Side,
}

#[test]
fn declared_side_cases() {
    let test_data = vec![
        SideCase {
            test_title: None,
            key: DYNRT_EXPOSE,
            expected: Side::Server,
        },
        SideCase {
            test_title: None,
            key: DYNRT_FN,
            expected: Side::Server,
        },
        SideCase {
            test_title: None,
            key: DYNRT_HOOK,
            expected: Side::Server,
        },
        SideCase {
            test_title: None,
            key: CONTENT_CELL_ID,
            expected: Side::Server,
        },
        SideCase {
            test_title: None,
            key: CONTENT_CODE,
            expected: Side::Client,
        },
        SideCase {
            test_title: None,
            key: CONTENT_SILENT,
            expected: Side::Client,
        },
        SideCase {
            test_title: None,
            key: MSG_EXECUTE_REQUEST,
            expected: Side::Shared,
        },
        SideCase {
            test_title: None,
            key: "something-custom",
            expected: Side::Shared,
        },
        SideCase {
            test_title: Some("vendor extension msg_types are server-handled".to_string()),
            key: MSG_DYNRT_REGISTER_KERNEL_REQUEST,
            expected: Side::Server,
        },
        SideCase {
            test_title: None,
            key: MSG_DYNRT_LIST_FNS_REQUEST,
            expected: Side::Server,
        },
        SideCase {
            test_title: None,
            key: DYNRT_SPEC,
            expected: Side::Server,
        },
        SideCase {
            test_title: None,
            key: DYNRT_REGISTER,
            expected: Side::Server,
        },
    ];
    let mut report = TestReport::new(
        "declared_side_cases",
        "declared_side home-side tagging of contract keys (src/domain/wire.rs)",
    );
    for case in &test_data {
        let title = new_test_title!(case.test_title);
        report.begin_case(title.clone());
        let got = declared_side(case.key);
        if got != case.expected {
            report.fail_case(format!(
                "{} => {:?}, expected {:?}",
                case.key, got, case.expected
            ));
        } else {
            report.pass(title.clone());
        }
    }
    report.finish();
}
