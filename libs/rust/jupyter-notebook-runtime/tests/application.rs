//! Data-driven suites for the jupyter-notebook-runtime APPLICATION layer
//! (ADR 0004/0009): src/application/message.rs (header/message factory, ISO
//! 8601 dates, parent correlation) and src/application/session.rs (notebook
//! metadata extraction + dynrt.expose resolution).

mod common;

use dyn_rt_jupyter_notebook_runtime::application::message::*;
use dyn_rt_jupyter_notebook_runtime::application::session::*;
use dyn_rt_jupyter_notebook_runtime::domain::wire::*;
use dyn_rt_reflect::{box_reflect, entity_map};
use dyn_rt_test_support::{TestReport, new_test_title};

struct IsoCase {
    test_title: Option<String>,
    unix: u64,
    expected: &'static str,
}

#[test]
fn iso8601_cases() {
    let test_data = vec![
        IsoCase {
            test_title: None,
            unix: 0,
            expected: "1970-01-01T00:00:00Z",
        },
        IsoCase {
            test_title: None,
            unix: 951_782_400,
            expected: "2000-02-29T00:00:00Z",
        },
        IsoCase {
            test_title: None,
            unix: 1_700_000_000,
            expected: "2023-11-14T22:13:20Z",
        },
        IsoCase {
            test_title: None,
            unix: 86_399,
            expected: "1970-01-01T23:59:59Z",
        },
    ];
    let mut report = TestReport::new(
        "iso8601_cases",
        "iso8601_from_unix civil-date conversion (src/application/message.rs)",
    );
    for case in &test_data {
        let title = new_test_title!(case.test_title);
        report.begin_case(title.clone());
        let got = iso8601_from_unix(case.unix);
        if got != case.expected {
            report.fail_case(format!("expected {:?}, got {got:?}", case.expected));
        } else {
            report.pass(title.clone());
        }
    }
    report.finish();
}

struct FactoryCase {
    test_title: Option<String>,
    check: fn() -> Option<String>,
}

#[test]
fn message_factory_cases() {
    let test_data: Vec<FactoryCase> = vec![
        FactoryCase {
            test_title: Some("next_msg_id is unique and msg-prefixed".to_string()),
            check: || {
                let a = next_msg_id();
                let b = next_msg_id();
                if a == b || !a.starts_with("msg-") {
                    return Some(format!("ids {a:?}, {b:?}"));
                }
                None
            },
        },
        FactoryCase {
            test_title: Some(
                "request() builds a parentless shell frame with content and protocol version"
                    .to_string(),
            ),
            check: || {
                let content = entity_map! { CONTENT_CODE => "1 + 1".to_string() };
                let msg = request(
                    "sess-1",
                    MSG_EXECUTE_REQUEST,
                    content.clone(),
                    JupyterChannel::Shell,
                );
                if msg.parent_header.is_some() {
                    return Some("request has a parent".to_string());
                }
                if msg.header.session != "sess-1"
                    || msg.header.msg_type != MSG_EXECUTE_REQUEST
                    || msg.header.version != PROTOCOL_VERSION
                    || msg.channel != JupyterChannel::Shell
                {
                    return Some(format!("bad header/channel: {:?}", msg.header));
                }
                if msg.content.get_str(CONTENT_CODE) != Some("1 + 1") {
                    return Some("content not carried".to_string());
                }
                None
            },
        },
        FactoryCase {
            test_title: Some(
                "reply() correlates parent_header and carries session/username".to_string(),
            ),
            check: || {
                let req = request(
                    "sess-9",
                    MSG_KERNEL_INFO_REQUEST,
                    entity_map! {},
                    JupyterChannel::Shell,
                );
                let rep = reply(
                    &req,
                    JupyterChannel::Shell,
                    MSG_KERNEL_INFO_REPLY,
                    entity_map! {},
                );
                if rep.header.session != "sess-9" || rep.header.username != "client" {
                    return Some("session/username not carried".to_string());
                }
                match &rep.parent_header {
                    Some(parent) if **parent == req.header => {}
                    _ => return Some("parent_header mismatch".to_string()),
                }
                if rep.header.msg_id == req.header.msg_id {
                    return Some("reply reuses the request msg_id".to_string());
                }
                None
            },
        },
        FactoryCase {
            test_title: Some(
                "status()/stream()/error_msg() build the right content shapes".to_string(),
            ),
            check: || {
                let req = request(
                    "s",
                    MSG_EXECUTE_REQUEST,
                    entity_map! {},
                    JupyterChannel::Shell,
                );
                let st = status(&req, STATE_BUSY);
                if st.channel != JupyterChannel::Iopub
                    || st.header.msg_type != MSG_STATUS
                    || st.content.get_str(CONTENT_EXECUTION_STATE) != Some(STATE_BUSY)
                {
                    return Some("bad status frame".to_string());
                }
                let sm = stream(&req, "stdout", "hello\n");
                if sm.header.msg_type != MSG_STREAM
                    || sm.content.get_str(CONTENT_NAME) != Some("stdout")
                    || sm.content.get_str(CONTENT_TEXT) != Some("hello\n")
                {
                    return Some("bad stream frame".to_string());
                }
                let em = error_msg(&req, "ValueError", "boom", vec!["line1".to_string()]);
                if em.header.msg_type != MSG_ERROR
                    || em.content.get_str(CONTENT_ENAME) != Some("ValueError")
                    || em.content.get_str(CONTENT_EVALUE) != Some("boom")
                {
                    return Some("bad error frame".to_string());
                }
                None
            },
        },
    ];
    let mut report = TestReport::new(
        "message_factory_cases",
        "message/header factory (src/application/message.rs)",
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

struct SessionCase {
    test_title: Option<String>,
    check: fn() -> Option<String>,
}

#[test]
fn session_metadata_cases() {
    let test_data: Vec<SessionCase> = vec![
        SessionCase {
            test_title: Some(
                "metadata_of extracts the notebook document's metadata entity".to_string(),
            ),
            check: || {
                let doc = entity_map! {
                    "nbformat" => 4i64,
                    NB_METADATA => entity_map! { "kernelspec" => entity_map!{ "name" => "dynrt-fn".to_string() } },
                };
                let metadata = metadata_of(&doc);
                if metadata.get("kernelspec").is_none() {
                    return Some("metadata not extracted".to_string());
                }
                None
            },
        },
        SessionCase {
            test_title: Some("metadata_of of a non-map or metadata-less doc is empty".to_string()),
            check: || {
                if !metadata_of(&box_reflect(42i64)).is_empty() {
                    return Some("scalar doc gave metadata".to_string());
                }
                let doc = entity_map! { "cells" => Vec::<String>::new() };
                if !metadata_of(&doc).is_empty() {
                    return Some("metadata-less doc gave metadata".to_string());
                }
                None
            },
        },
        SessionCase {
            test_title: Some(
                "exposed_slugs unions notebook- and cell-level dynrt.expose without duplicates"
                    .to_string(),
            ),
            check: || {
                let notebook = entity_map! {
                    DYNRT_METADATA => entity_map! { DYNRT_EXPOSE => vec!["fetch".to_string(), "render".to_string()] }
                };
                let cell = entity_map! {
                    DYNRT_METADATA => entity_map! { DYNRT_EXPOSE => vec!["render".to_string(), "emit".to_string()] }
                };
                let slugs = exposed_slugs(&notebook, Some(&cell));
                if slugs
                    != vec![
                        "fetch".to_string(),
                        "render".to_string(),
                        "emit".to_string(),
                    ]
                {
                    return Some(format!("slugs = {slugs:?}"));
                }
                None
            },
        },
        SessionCase {
            test_title: Some(
                "exposed_slugs with no cell metadata is the notebook list only".to_string(),
            ),
            check: || {
                let notebook = entity_map! {
                    DYNRT_METADATA => entity_map! { DYNRT_EXPOSE => vec!["fetch".to_string()] }
                };
                let slugs = exposed_slugs(&notebook, None);
                if slugs != vec!["fetch".to_string()] {
                    return Some(format!("slugs = {slugs:?}"));
                }
                if !exposed_slugs(&entity_map! {}, None).is_empty() {
                    return Some("empty metadata gave slugs".to_string());
                }
                None
            },
        },
    ];
    let mut report = TestReport::new(
        "session_metadata_cases",
        "metadata extraction + dynrt.expose resolution (src/application/session.rs)",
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
