//! Data-driven suites for the jupyter-notebook-runtime APPLICATION layer
//! (ADR 0004/0009): src/application/message.rs (header/message factory, ISO
//! 8601 dates, parent correlation) and src/application/session.rs (notebook
//! metadata extraction + dynrt.expose resolution).

#[path = "../common/mod.rs"]
mod common;

use dyn_rt_jupyter_notebook_runtime::application::message::*;
use dyn_rt_jupyter_notebook_runtime::application::server::*;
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

// ---------------------------------------------------------------------------
// server notebook helpers + client outputs/wait (application/server, application/client)
// ---------------------------------------------------------------------------

use dyn_rt_jupyter_notebook_runtime::application::client::{ReplyWaiter, apply_execution_outputs};
use dyn_rt_jupyter_notebook_runtime::application::server::cell_by_id;
use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

fn sample_doc() -> dyn_rt_reflect::EntityMap {
    entity_map! {
        NB_CELLS => vec![
            entity_map! { CELL_ID => "c1".to_string(), CELL_TYPE => "code".to_string(), CELL_SOURCE => "1+1".to_string() },
            entity_map! { CELL_ID => "c2".to_string(), CELL_TYPE => "code".to_string(), CELL_SOURCE => "2+2".to_string() },
        ],
        NB_METADATA => entity_map! { "kernelspec" => entity_map!{ "name" => "dynrt-fn".to_string() } },
    }
}

struct NotebookCase {
    test_title: Option<String>,
    check: fn() -> Option<String>,
}

#[test]
fn notebook_helper_cases() {
    let test_data: Vec<NotebookCase> = vec![
        NotebookCase {
            test_title: Some("cell_by_id locates a cell in the stored notebook document".to_string()),
            check: || {
                let doc = sample_doc();
                let cell = cell_by_id(&doc, "c2");
                match cell.and_then(|c| c.get_str(CELL_SOURCE).map(|s| s.to_string())) {
                    Some(source) if source == "2+2" => None,
                    other => Some(format!("cell c2 source = {other:?}")),
                }
            },
        },
        NotebookCase {
            test_title: Some("cell_by_id of an unknown id is None".to_string()),
            check: || {
                if cell_by_id(&sample_doc(), "nope").is_some() {
                    return Some("unexpected cell".to_string());
                }
                None
            },
        },
        NotebookCase {
            test_title: Some("apply_execution_outputs merges outputs + execution_count into the cell, leaving others untouched".to_string()),
            check: || {
                let doc = sample_doc();
                let outputs = vec![entity_map! { "output_type" => "stream".to_string(), "name" => "stdout".to_string(), "text" => "hi".to_string() }];
                let updated = apply_execution_outputs(&doc, "c1", outputs, 7);
                let cell = cell_by_id(&updated, "c1").expect("c1 present");
                if cell.get_i64(CELL_EXECUTION_COUNT) != Some(7) {
                    return Some("execution_count not set".to_string());
                }
                if cell.get(CELL_OUTPUTS).is_none() {
                    return Some("outputs not set".to_string());
                }
                // original document untouched
                if cell_by_id(&doc, "c1").unwrap().get(CELL_OUTPUTS).is_some() {
                    return Some("input document mutated".to_string());
                }
                // other cell untouched
                if cell_by_id(&updated, "c2").unwrap().get(CELL_OUTPUTS).is_some() {
                    return Some("c2 was modified".to_string());
                }
                None
            },
        },
    ];
    let mut report = TestReport::new(
        "notebook_helper_cases",
        "cell_by_id + apply_execution_outputs (src/application/server/notebook.rs, src/application/client/outputs.rs)",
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

#[test]
fn reply_waiter_cases() {
    let mut report = TestReport::new(
        "reply_waiter_cases",
        "ReplyWaiter correlate-by-parent_header with deadline/withdraw (src/application/client/wait.rs)",
    );
    let log: Rc<RefCell<Vec<JupyterMessage>>> = Rc::new(RefCell::new(Vec::new()));
    let waiter = ReplyWaiter::new(log.clone());

    // a request and its correlated reply
    let req = request(
        "s",
        MSG_EXECUTE_REQUEST,
        entity_map! { CONTENT_CODE => "1".to_string() },
        JupyterChannel::Shell,
    );
    let req_id = req.header.msg_id.clone();
    waiter.register(&req_id);
    log.borrow_mut().push(reply(
        &req,
        JupyterChannel::Shell,
        MSG_EXECUTE_REPLY,
        entity_map! { CONTENT_STATUS => "ok".to_string() },
    ));
    report.begin_case(new_test_title!(None::<String>));
    match waiter.wait_for_reply(&req_id, Duration::from_millis(50)) {
        Some(msg) if msg.header.msg_type == MSG_EXECUTE_REPLY => {
            report.pass(new_test_title!(None::<String>))
        }
        other => report.fail_case(format!("expected execute_reply, got {other:?}")),
    }

    // withdraw before any reply -> None
    let req2 = request(
        "s",
        MSG_KERNEL_INFO_REQUEST,
        entity_map! {},
        JupyterChannel::Shell,
    );
    let req2_id = req2.header.msg_id.clone();
    waiter.register(&req2_id);
    report.begin_case(new_test_title!(None::<String>));
    if waiter.withdraw(&req2_id)
        && waiter
            .wait_for_reply(&req2_id, Duration::from_millis(50))
            .is_none()
    {
        report.pass(new_test_title!(None::<String>));
    } else {
        report.fail_case("withdraw did not cancel the wait".to_string());
    }

    // deadline with no reply -> None
    let req3 = request(
        "s",
        MSG_KERNEL_INFO_REQUEST,
        entity_map! {},
        JupyterChannel::Shell,
    );
    let req3_id = req3.header.msg_id.clone();
    waiter.register(&req3_id);
    report.begin_case(new_test_title!(None::<String>));
    if waiter
        .wait_for_reply(&req3_id, Duration::from_millis(20))
        .is_none()
    {
        report.pass(new_test_title!(None::<String>));
    } else {
        report.fail_case("deadline did not fire".to_string());
    }
    report.finish();
}
