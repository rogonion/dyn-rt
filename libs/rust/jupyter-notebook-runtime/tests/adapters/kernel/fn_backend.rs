//! Data-driven end-to-end suite for the `fn` backend adapter (ADR 0004/0009):
//! src/adapters/fn_backend.rs — a notebook-runtime `FnKernel` behind the
//! Jupyter `KernelBackend` port: the protocol state machine (busy/idle,
//! parent_header), execute_request → in-program fn cell, output→frame mapping,
//! execution counts, and `metadata.dynrt.expose` validation.

use std::rc::Rc;

use crate::common::Collect;
use dyn_rt_jupyter_notebook_runtime::adapters::block_on::block_on;
use dyn_rt_jupyter_notebook_runtime::adapters::kernel::fn_backend::{
    FN_KERNEL_NAME, FnBackendKernel,
};
use dyn_rt_jupyter_notebook_runtime::adapters::kernel::fn_kernel::FnKernel;
use dyn_rt_jupyter_notebook_runtime::adapters::kernel::runtimes::handler;
use dyn_rt_jupyter_notebook_runtime::application::message::request;
use dyn_rt_jupyter_notebook_runtime::domain::kernel::KernelBackend;
use dyn_rt_jupyter_notebook_runtime::domain::models::ExecutionContext;
use dyn_rt_jupyter_notebook_runtime::domain::wire::*;
use dyn_rt_jupyter_notebook_runtime::domain::wire::{DYNRT_ARGS, DYNRT_FN};
use dyn_rt_reflect::{EntityMap, box_reflect, entity_map};
use dyn_rt_test_support::{TestReport, new_test_title};

/// A fresh kernel with two registered fns: `add` returns a bare result entity
/// (`{value}`), `shout` returns an nbformat outputs list with a stream output.
fn test_kernel() -> Rc<FnKernel> {
    Rc::new(
        FnKernel::new()
            .register(
                "add",
                &["a", "b"],
                handler(|_ctx, args| {
                    let a = args.get_i64("a").unwrap_or(0);
                    let b = args.get_i64("b").unwrap_or(0);
                    Ok(entity_map! { "value" => a + b })
                }),
            )
            .register(
                "shout",
                &["text"],
                handler(|_ctx, args| {
                    let text = args.get_str("text").unwrap_or("").to_string();
                    Ok(entity_map! {
                        "outputs" => vec![entity_map! {
                            "output_type" => "stream".to_string(),
                            "name" => "stdout".to_string(),
                            "text" => format!("{text}!"),
                        }]
                    })
                }),
            ),
    )
}

fn execute_request(code: &str, fn_slug: Option<(&str, EntityMap)>) -> JupyterMessage {
    let mut msg = request(
        "sess-1",
        MSG_EXECUTE_REQUEST,
        entity_map! { CONTENT_CODE => code.to_string() },
        JupyterChannel::Shell,
    );
    if let Some((slug, args)) = fn_slug {
        msg.metadata.insert(
            DYNRT_METADATA,
            box_reflect(entity_map! { DYNRT_FN => slug.to_string(), DYNRT_ARGS => args }),
        );
    }
    msg
}

fn ctx_with_notebook_metadata(notebook_metadata: EntityMap) -> ExecutionContext {
    ExecutionContext {
        session_id: "sess-1".to_string(),
        notebook_metadata,
        cell_metadata: None,
    }
}

fn plain_ctx() -> ExecutionContext {
    ctx_with_notebook_metadata(EntityMap::new())
}

struct BackendCase {
    test_title: Option<String>,
    requests: Vec<JupyterMessage>,
    ctx: ExecutionContext,
    /// Expected (channel, msg_type) sequence over all requests.
    expect_types: Vec<(&'static str, &'static str)>,
    /// Extra content checks; returns Some(reason) on failure.
    check: fn(&[JupyterMessage]) -> Option<String>,
}

macro_rules! backend_case {
    ($requests:expr, $ctx:expr, $expect:expr, $check:expr $(, test_title = $title:expr)?) => {
        BackendCase {
            test_title: None $(.or(Some($title.to_string())))?,
            requests: $requests,
            ctx: $ctx,
            expect_types: $expect,
            check: $check,
        }
    };
}

fn ok() -> Option<String> {
    None
}

#[test]
fn fn_backend_cases() {
    let test_data: Vec<BackendCase> = vec![
        backend_case!(
            vec![request(
                "sess-1",
                MSG_KERNEL_INFO_REQUEST,
                entity_map! {},
                JupyterChannel::Shell
            )],
            plain_ctx(),
            vec![("shell", MSG_KERNEL_INFO_REPLY)],
            |msgs| {
                let reply = &msgs[0];
                if reply.content.get_str(CONTENT_STATUS) != Some("ok") {
                    return Some("status not ok".to_string());
                }
                if reply.content.get_str("implementation") != Some(FN_KERNEL_NAME) {
                    return Some("wrong implementation".to_string());
                }
                if reply.content.get_str("protocol_version") != Some(PROTOCOL_VERSION) {
                    return Some("wrong protocol version".to_string());
                }
                if reply.parent_header.is_none() {
                    return Some("no parent_header".to_string());
                }
                None
            },
            test_title = "kernel_info_request is answered by the provided handle_request with info + parent correlation"
        ),
        backend_case!(
            vec![execute_request(
                "add",
                Some(("add", entity_map! { "a" => 1i64, "b" => 2i64 }))
            )],
            plain_ctx(),
            vec![
                ("iopub", MSG_STATUS),
                ("iopub", MSG_EXECUTE_INPUT),
                ("iopub", MSG_EXECUTE_RESULT),
                ("shell", MSG_EXECUTE_REPLY),
                ("iopub", MSG_STATUS),
            ],
            |msgs| {
                if msgs[0].content.get_str(CONTENT_EXECUTION_STATE) != Some(STATE_BUSY) {
                    return Some("first status not busy".to_string());
                }
                if msgs[4].content.get_str(CONTENT_EXECUTION_STATE) != Some(STATE_IDLE) {
                    return Some("last status not idle".to_string());
                }
                if msgs[1].content.get_i64(CONTENT_EXECUTION_COUNT) != Some(1) {
                    return Some("execute_input count != 1".to_string());
                }
                let data = msgs[2]
                    .content
                    .get(CONTENT_DATA)
                    .and_then(|d| d.reflect_as_any().downcast_ref::<EntityMap>().cloned());
                let text =
                    data.and_then(|d| d.get("text/plain").and_then(|v| v.reflect_scalar_string()));
                if text.as_deref() != Some("{value:3}") {
                    return Some(format!("execute_result text/plain = {text:?}"));
                }
                if msgs[3].content.get_str(CONTENT_STATUS) != Some("ok")
                    || msgs[3].content.get_i64(CONTENT_EXECUTION_COUNT) != Some(1)
                {
                    return Some("execute_reply not ok/1".to_string());
                }
                // every emitted frame correlates to the request
                for m in msgs {
                    if m.parent_header.is_none() {
                        return Some("frame without parent_header".to_string());
                    }
                }
                None
            },
            test_title = "execute_request runs the fn cell: busy, execute_input, execute_result, reply ok, idle — all parent-correlated"
        ),
        backend_case!(
            vec![
                execute_request(
                    "add",
                    Some(("add", entity_map! { "a" => 1i64, "b" => 1i64 }))
                ),
                execute_request(
                    "add",
                    Some(("add", entity_map! { "a" => 2i64, "b" => 2i64 }))
                ),
            ],
            plain_ctx(),
            vec![
                ("iopub", MSG_STATUS),
                ("iopub", MSG_EXECUTE_INPUT),
                ("iopub", MSG_EXECUTE_RESULT),
                ("shell", MSG_EXECUTE_REPLY),
                ("iopub", MSG_STATUS),
                ("iopub", MSG_STATUS),
                ("iopub", MSG_EXECUTE_INPUT),
                ("iopub", MSG_EXECUTE_RESULT),
                ("shell", MSG_EXECUTE_REPLY),
                ("iopub", MSG_STATUS),
            ],
            |msgs| {
                if msgs[1].content.get_i64(CONTENT_EXECUTION_COUNT) != Some(1)
                    || msgs[6].content.get_i64(CONTENT_EXECUTION_COUNT) != Some(2)
                {
                    return Some("execution counts not 1 then 2".to_string());
                }
                None
            },
            test_title = "execution_count increments across requests on one backend"
        ),
        backend_case!(
            vec![{
                let mut msg = execute_request(
                    "add",
                    Some(("add", entity_map! { "a" => 5i64, "b" => 5i64 })),
                );
                msg.content.insert(CONTENT_SILENT, box_reflect(true));
                msg
            }],
            plain_ctx(),
            vec![
                ("iopub", MSG_STATUS),
                ("iopub", MSG_EXECUTE_RESULT),
                ("shell", MSG_EXECUTE_REPLY),
                ("iopub", MSG_STATUS),
            ],
            |msgs| {
                // silent: no execute_input, count stays 0, store_history false
                if msgs[2].content.get_i64(CONTENT_EXECUTION_COUNT) != Some(0) {
                    return Some("silent execute bumped the count".to_string());
                }
                if msgs[2]
                    .content
                    .get(CONTENT_STORE_HISTORY)
                    .and_then(|v| v.reflect_scalar_bool())
                    != Some(false)
                {
                    return Some("store_history not false".to_string());
                }
                None
            },
            test_title = "silent execute skips execute_input and does not increment the count"
        ),
        backend_case!(
            vec![execute_request(
                "shout",
                Some(("shout", entity_map! { "text" => "hi".to_string() }))
            )],
            plain_ctx(),
            vec![
                ("iopub", MSG_STATUS),
                ("iopub", MSG_EXECUTE_INPUT),
                ("iopub", MSG_STREAM),
                ("shell", MSG_EXECUTE_REPLY),
                ("iopub", MSG_STATUS),
            ],
            |msgs| {
                if msgs[2].content.get_str(CONTENT_NAME) != Some("stdout")
                    || msgs[2].content.get_str(CONTENT_TEXT) != Some("hi!")
                {
                    return Some("stream frame mismatch".to_string());
                }
                if msgs[3].content.get_str(CONTENT_STATUS) != Some("ok") {
                    return Some("reply not ok".to_string());
                }
                None
            },
            test_title = "nbformat outputs list maps to iopub frames (stream)"
        ),
        backend_case!(
            vec![execute_request("nope", Some(("nope", entity_map! {})))],
            plain_ctx(),
            vec![
                ("iopub", MSG_STATUS),
                ("iopub", MSG_EXECUTE_INPUT),
                ("iopub", MSG_ERROR),
                ("shell", MSG_EXECUTE_REPLY),
                ("iopub", MSG_STATUS),
            ],
            |msgs| {
                if msgs[3].content.get_str(CONTENT_STATUS) != Some("error") {
                    return Some("reply not error".to_string());
                }
                if msgs[2].content.get_str(CONTENT_ENAME).is_none() {
                    return Some("error frame missing ename".to_string());
                }
                if msgs[4].content.get_str(CONTENT_EXECUTION_STATE) != Some(STATE_IDLE) {
                    return Some("idle not guaranteed after error".to_string());
                }
                None
            },
            test_title = "unknown fn slug: error frame + error reply, idle still guaranteed"
        ),
        backend_case!(
            vec![execute_request(
                "add",
                Some(("add", entity_map! { "a" => 1i64, "b" => 2i64 }))
            )],
            ctx_with_notebook_metadata(entity_map! {
                DYNRT_METADATA => entity_map! { DYNRT_EXPOSE => vec!["add".to_string()] }
            }),
            vec![
                ("iopub", MSG_STATUS),
                ("iopub", MSG_EXECUTE_INPUT),
                ("iopub", MSG_EXECUTE_RESULT),
                ("shell", MSG_EXECUTE_REPLY),
                ("iopub", MSG_STATUS),
            ],
            |msgs| {
                if msgs[3].content.get_str(CONTENT_STATUS) != Some("ok") {
                    return Some("registered expose slug should pass".to_string());
                }
                None
            },
            test_title = "dynrt.expose with a registered slug executes normally"
        ),
        backend_case!(
            vec![execute_request(
                "add",
                Some(("add", entity_map! { "a" => 1i64, "b" => 2i64 }))
            )],
            ctx_with_notebook_metadata(entity_map! {
                DYNRT_METADATA => entity_map! { DYNRT_EXPOSE => vec!["ghost".to_string()] }
            }),
            vec![
                ("iopub", MSG_STATUS),
                ("iopub", MSG_ERROR),
                ("shell", MSG_EXECUTE_REPLY),
                ("iopub", MSG_STATUS),
            ],
            |msgs| {
                if msgs[1].content.get_str(CONTENT_ENAME) != Some("ExposedFunctionNotFound") {
                    return Some(format!(
                        "ename = {:?}",
                        msgs[1].content.get_str(CONTENT_ENAME)
                    ));
                }
                if msgs[2].content.get_str(CONTENT_STATUS) != Some("error") {
                    return Some("reply not error".to_string());
                }
                None
            },
            test_title =
                "dynrt.expose with an unregistered slug fails with ExposedFunctionNotFound"
        ),
        backend_case!(
            vec![request(
                "sess-1",
                MSG_IS_COMPLETE_REQUEST,
                entity_map! { CONTENT_CODE => "let x =".to_string() },
                JupyterChannel::Shell
            )],
            plain_ctx(),
            vec![("shell", MSG_IS_COMPLETE_REPLY)],
            |msgs| {
                if msgs[0].content.get_str(CONTENT_STATUS) != Some("complete") {
                    return Some("not complete".to_string());
                }
                None
            },
            test_title = "is_complete_request is answered complete by the fn backend"
        ),
        backend_case!(
            vec![request(
                "sess-1",
                MSG_COMPLETE_REQUEST,
                entity_map! {},
                JupyterChannel::Shell
            )],
            plain_ctx(),
            vec![],
            |_msgs| None, // error asserted by the runner via expect_error
            test_title = "unsupported message type is an explicit error, never a silent reply"
        ),
    ];

    let mut report = TestReport::new(
        "fn_backend_cases",
        "FnBackendKernel end-to-end over the KernelBackend port (src/adapters/fn_backend.rs)",
    );
    for case in &test_data {
        let title = new_test_title!(case.test_title);
        report.begin_case(title.clone());
        let kernel = test_kernel();
        let backend = FnBackendKernel::new(kernel);
        let sink = Collect::new();
        let mut failed: Option<String> = None;
        let all_msgs: Vec<JupyterMessage>;
        for req in &case.requests {
            let result = block_on(backend.handle_request(req.clone(), &case.ctx, &sink));
            if case.requests.len() == 1 && case.expect_types.is_empty() {
                // the unsupported-message case expects an Err
                if result.is_ok() {
                    failed = Some("expected UnsupportedMessage error, got Ok".to_string());
                }
                continue;
            }
            if let Err(e) = result {
                failed = Some(format!("handle_request error: {e}"));
                break;
            }
        }
        if failed.is_none() {
            all_msgs = sink.snapshot();
            let got_types: Vec<(String, String)> = all_msgs
                .iter()
                .map(|m| (m.channel.as_str().to_string(), m.header.msg_type.clone()))
                .collect();
            let want_types: Vec<(String, String)> = case
                .expect_types
                .iter()
                .map(|(c, t)| (c.to_string(), t.to_string()))
                .collect();
            if got_types != want_types {
                let evals: Vec<String> = all_msgs
                    .iter()
                    .filter(|m| m.header.msg_type == MSG_ERROR)
                    .filter_map(|m| m.content.get_str(CONTENT_EVALUE).map(|s| s.to_string()))
                    .collect();
                failed = Some(format!(
                    "type sequence: expected {want_types:?}, got {got_types:?} (error evalues: {evals:?})"
                ));
            } else if let Some(reason) = (case.check)(&all_msgs) {
                failed = Some(reason);
            }
        }
        match failed {
            None => report.pass(title.clone()),
            Some(reason) => report.fail_case(reason),
        }
    }
    report.finish();
}

// keep ok() referenced for table readability
#[allow(dead_code)]
fn _keep(_: fn() -> Option<String>) {
    let _ = ok;
}
