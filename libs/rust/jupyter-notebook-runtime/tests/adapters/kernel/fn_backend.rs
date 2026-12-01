//! Data-driven end-to-end suite for the pure `fn` kernel backend (ADR
//! 0004/0009): src/adapters/kernel/fn_backend.rs — a `KernelBackend` whose only
//! state is an fn registry (no Locator/KernelDispatcher/NotebookRuntime): the
//! protocol state machine (busy/idle, parent_header), execute_request → fn
//! invocation via `metadata.dynrt {fn, args}` or code-as-slug, output→frame
//! mapping, execution counts, `metadata.dynrt.expose` validation, the
//! in-program `FnRegistry` door (incl. via `as_any` downcast), and the
//! wire-refused registration.

use std::rc::Rc;

use crate::common::Collect;
use dyn_rt_jupyter_notebook_runtime::adapters::block_on::block_on;
use dyn_rt_jupyter_notebook_runtime::adapters::kernel::fn_backend::{
    FN_KERNEL_NAME, FnKernelBackend,
};
use dyn_rt_jupyter_notebook_runtime::application::message::request;
use dyn_rt_jupyter_notebook_runtime::domain::extensions::{FnRegistry, FnRegistryError};
use dyn_rt_jupyter_notebook_runtime::domain::kernel::{KernelBackend, KernelBackendError};
use dyn_rt_jupyter_notebook_runtime::domain::models::ExecutionContext;
use dyn_rt_jupyter_notebook_runtime::domain::wire::*;
use dyn_rt_reflect::{EntityMap, box_reflect, entity_map};
use dyn_rt_test_support::{TestReport, new_test_title};

/// A fresh backend with two fns registered through the in-program door:
/// `add` returns a bare result entity (`{value}`), `shout` returns an nbformat
/// outputs list with a stream output.
fn test_backend() -> FnKernelBackend {
    let backend = FnKernelBackend::new();
    backend
        .register_fn(
            "add",
            vec!["a".to_string(), "b".to_string()],
            Rc::new(|args| {
                let a = args.get_i64("a").unwrap_or(0);
                let b = args.get_i64("b").unwrap_or(0);
                Ok(entity_map! { "value" => a + b })
            }),
        )
        .expect("register add");
    backend
        .register_fn(
            "shout",
            vec!["text".to_string()],
            Rc::new(|args| {
                let text = args.get_str("text").unwrap_or("").to_string();
                Ok(entity_map! {
                    "outputs" => vec![entity_map! {
                        "output_type" => "stream".to_string(),
                        "name" => "stdout".to_string(),
                        "text" => format!("{text}!"),
                    }]
                })
            }),
        )
        .expect("register shout");
    backend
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

fn plain_ctx() -> ExecutionContext {
    ExecutionContext {
        session_id: "sess-1".to_string(),
        notebook_metadata: EntityMap::new(),
        cell_metadata: None,
    }
}

fn ctx_with_notebook_metadata(notebook_metadata: EntityMap) -> ExecutionContext {
    ExecutionContext {
        session_id: "sess-1".to_string(),
        notebook_metadata,
        cell_metadata: None,
    }
}

/// Run one request through the provided `handle_request` and collect frames.
fn run(
    backend: &FnKernelBackend,
    msg: JupyterMessage,
    ctx: &ExecutionContext,
) -> Vec<JupyterMessage> {
    let sink = Collect::new();
    let log = sink.messages.clone();
    block_on(backend.handle_request(msg, ctx, &sink)).expect("handle_request ok");
    log.borrow().clone()
}

fn types(frames: &[JupyterMessage]) -> Vec<String> {
    frames.iter().map(|m| m.header.msg_type.clone()).collect()
}

fn shell_reply<'a>(frames: &'a [JupyterMessage], req_id: &str) -> Option<&'a JupyterMessage> {
    frames.iter().find(|m| {
        m.header.msg_type == MSG_EXECUTE_REPLY
            && m.parent_header.as_ref().is_some_and(|p| p.msg_id == req_id)
    })
}

struct FnCase {
    test_title: Option<String>,
    check: fn() -> Option<String>,
}

#[test]
fn fn_backend_cases() {
    let test_data: Vec<FnCase> = vec![
        FnCase {
            test_title: Some(
                "kernel_info_request is answered by the provided handle_request with the fn kernel info"
                    .to_string(),
            ),
            check: || {
                let backend = test_backend();
                let msg = request("s", MSG_KERNEL_INFO_REQUEST, entity_map! {}, JupyterChannel::Shell);
                let frames = run(&backend, msg, &plain_ctx());
                let reply = frames
                    .iter()
                    .find(|m| m.header.msg_type == MSG_KERNEL_INFO_REPLY)?;
                if reply.content.get_str("implementation") != Some(FN_KERNEL_NAME) {
                    return Some(format!("implementation = {:?}", reply.content.get_str("implementation")));
                }
                if reply.content.get_str("protocol_version") != Some(PROTOCOL_VERSION) {
                    return Some("protocol_version mismatch".to_string());
                }
                None
            },
        },
        FnCase {
            test_title: Some(
                "execute via metadata.dynrt {fn, args}: busy → execute_input → execute_result → execute_reply ok → idle, all parent-correlated"
                    .to_string(),
            ),
            check: || {
                let backend = test_backend();
                let msg = execute_request("ignored", Some(("add", entity_map! { "a" => 2i64, "b" => 3i64 })));
                let req_id = msg.header.msg_id.clone();
                let frames = run(&backend, msg, &plain_ctx());
                let t = types(&frames);
                let expected = vec![
                    MSG_STATUS.to_string(),
                    MSG_EXECUTE_INPUT.to_string(),
                    MSG_EXECUTE_RESULT.to_string(),
                    MSG_EXECUTE_REPLY.to_string(),
                    MSG_STATUS.to_string(),
                ];
                if t != expected {
                    return Some(format!("frame types {t:?} != {expected:?}"));
                }
                if frames[0].content.get_str(CONTENT_EXECUTION_STATE) != Some(STATE_BUSY)
                    || frames[4].content.get_str(CONTENT_EXECUTION_STATE) != Some(STATE_IDLE)
                {
                    return Some("busy/idle bracket missing".to_string());
                }
                for f in &frames {
                    if f.parent_header.as_ref().is_none_or(|p| p.msg_id != req_id) {
                        return Some(format!("{} not parent-correlated", f.header.msg_type));
                    }
                }
                let reply = shell_reply(&frames, &req_id)?;
                if reply.content.get_str(CONTENT_STATUS) != Some("ok") {
                    return Some(format!("status = {:?}", reply.content.get_str(CONTENT_STATUS)));
                }
                if reply.content.get_i64(CONTENT_EXECUTION_COUNT) != Some(1) {
                    return Some("execution_count != 1".to_string());
                }
                let result = frames
                    .iter()
                    .find(|m| m.header.msg_type == MSG_EXECUTE_RESULT)?;
                let data = result.content.get(CONTENT_DATA)?;
                let data = data.reflect_as_any().downcast_ref::<EntityMap>()?;
                let plain = data.get("text/plain")?.reflect_scalar_string()?;
                if plain != "{value:5}" {
                    return Some(format!("text/plain = {plain:?}"));
                }
                None
            },
        },
        FnCase {
            test_title: Some(
                "execute via content.code naming a registered slug (vanilla-client style) uses metadata args"
                    .to_string(),
            ),
            check: || {
                let backend = test_backend();
                let mut msg = execute_request("add", None);
                msg.metadata.insert(
                    DYNRT_METADATA,
                    box_reflect(entity_map! { DYNRT_ARGS => entity_map! { "a" => 4i64, "b" => 5i64 } }),
                );
                let req_id = msg.header.msg_id.clone();
                let frames = run(&backend, msg, &plain_ctx());
                let reply = shell_reply(&frames, &req_id)?;
                if reply.content.get_str(CONTENT_STATUS) != Some("ok") {
                    return Some("not ok".to_string());
                }
                None
            },
        },
        FnCase {
            test_title: Some(
                "a result entity with an nbformat outputs list maps each output to its iopub frame (stream)"
                    .to_string(),
            ),
            check: || {
                let backend = test_backend();
                let msg = execute_request(
                    "shout",
                    Some(("shout", entity_map! { "text" => "hey".to_string() })),
                );
                let frames = run(&backend, msg, &plain_ctx());
                let stream = frames.iter().find(|m| m.header.msg_type == MSG_STREAM)?;
                if stream.content.get_str("text") != Some("hey!") {
                    return Some(format!("stream text = {:?}", stream.content.get_str("text")));
                }
                None
            },
        },
        FnCase {
            test_title: Some("unknown fn slug → error frame + execute_reply error (ename FnNotFound), still bracketed by busy/idle".to_string()),
            check: || {
                let backend = test_backend();
                let msg = execute_request("nope", None);
                let req_id = msg.header.msg_id.clone();
                let frames = run(&backend, msg, &plain_ctx());
                let reply = shell_reply(&frames, &req_id)?;
                if reply.content.get_str(CONTENT_STATUS) != Some("error")
                    || reply.content.get_str("ename") != Some("FnNotFound")
                {
                    return Some(format!("reply = {:?}", reply.content.get_str(CONTENT_STATUS)));
                }
                if !frames.iter().any(|m| m.header.msg_type == MSG_ERROR) {
                    return Some("no error frame".to_string());
                }
                if frames.first()?.header.msg_type != MSG_STATUS
                    || frames.last()?.header.msg_type != MSG_STATUS
                {
                    return Some("busy/idle bracket missing".to_string());
                }
                None
            },
        },
        FnCase {
            test_title: Some("missing required arg → FnMissingArg error reply".to_string()),
            check: || {
                let backend = test_backend();
                let msg = execute_request("add", Some(("add", entity_map! { "a" => 1i64 })));
                let req_id = msg.header.msg_id.clone();
                let frames = run(&backend, msg, &plain_ctx());
                let reply = shell_reply(&frames, &req_id)?;
                if reply.content.get_str("ename") != Some("FnMissingArg") {
                    return Some(format!("ename = {:?}", reply.content.get_str("ename")));
                }
                None
            },
        },
        FnCase {
            test_title: Some(
                "wire-level fn registration is refused explicitly (RegistrationUnsupported) — vanilla clients invoke only"
                    .to_string(),
            ),
            check: || {
                let backend = test_backend();
                let mut msg = execute_request("x", None);
                msg.metadata.insert(
                    DYNRT_METADATA,
                    box_reflect(entity_map! { DYNRT_REGISTER => "evil".to_string() }),
                );
                let req_id = msg.header.msg_id.clone();
                let frames = run(&backend, msg, &plain_ctx());
                let reply = shell_reply(&frames, &req_id)?;
                if reply.content.get_str("ename") != Some("RegistrationUnsupported") {
                    return Some(format!("ename = {:?}", reply.content.get_str("ename")));
                }
                if backend.has_fn("evil") {
                    return Some("fn was registered over the wire".to_string());
                }
                None
            },
        },
        FnCase {
            test_title: Some(
                "metadata.dynrt.expose naming an unregistered slug → ExposedFunctionNotFound"
                    .to_string(),
            ),
            check: || {
                let backend = test_backend();
                let ctx = ctx_with_notebook_metadata(entity_map! {
                    DYNRT_METADATA => entity_map! { DYNRT_EXPOSE => vec!["ghost".to_string()] }
                });
                let msg = execute_request("add", Some(("add", entity_map! { "a" => 1i64, "b" => 2i64 })));
                let req_id = msg.header.msg_id.clone();
                let frames = run(&backend, msg, &ctx);
                let reply = shell_reply(&frames, &req_id)?;
                if reply.content.get_str("ename") != Some("ExposedFunctionNotFound") {
                    return Some(format!("ename = {:?}", reply.content.get_str("ename")));
                }
                None
            },
        },
        FnCase {
            test_title: Some("silent execution skips execute_input and does not bump the count".to_string()),
            check: || {
                let backend = test_backend();
                let mut msg = execute_request("add", Some(("add", entity_map! { "a" => 1i64, "b" => 1i64 })));
                msg.content.insert(CONTENT_SILENT, box_reflect(true));
                let req_id = msg.header.msg_id.clone();
                let frames = run(&backend, msg, &plain_ctx());
                if frames.iter().any(|m| m.header.msg_type == MSG_EXECUTE_INPUT) {
                    return Some("execute_input emitted despite silent".to_string());
                }
                let reply = shell_reply(&frames, &req_id)?;
                if reply.content.get_i64(CONTENT_EXECUTION_COUNT) != Some(0) {
                    return Some("count bumped despite silent".to_string());
                }
                if backend.execution_count() != 0 {
                    return Some("backend count bumped".to_string());
                }
                None
            },
        },
        FnCase {
            test_title: Some(
                "in-program door: register_fn/unregister_fn/list_fns, and as_any downcast to FnRegistry from a dyn KernelBackend"
                    .to_string(),
            ),
            check: || {
                let backend = Rc::new(test_backend());
                let boxed: Rc<dyn KernelBackend> = backend.clone();
                let registry = boxed.as_any().downcast_ref::<FnKernelBackend>().expect("as_any");
                if !registry.has_fn("add") || registry.list_fns() != vec!["add".to_string(), "shout".to_string()] {
                    return Some(format!("list_fns = {:?}", registry.list_fns()));
                }
                match registry.register_fn("add", vec![], Rc::new(|_| Ok(EntityMap::new()))) {
                    Err(FnRegistryError::FnExists(slug)) if slug == "add" => {}
                    other => return Some(format!("duplicate register: {other:?}")),
                }
                if let Err(e) = registry.register_fn(
                    "double",
                    vec!["value".to_string()],
                    Rc::new(|args| {
                        Ok(entity_map! { "value" => args.get_i64("value").unwrap_or(0) * 2 })
                    }),
                ) {
                    return Some(format!("register double: {e}"));
                }
                if let Err(e) = registry.unregister_fn("shout") {
                    return Some(format!("unregister shout: {e}"));
                }
                if registry.has_fn("shout") {
                    return Some("shout still registered".to_string());
                }
                if backend.list_fns().contains(&"shout".to_string()) {
                    return Some("backend view diverged".to_string());
                }
                None
            },
        },
        FnCase {
            test_title: Some("dynrt.list_fns_request on shell → reply with the registered slugs".to_string()),
            check: || {
                let backend = test_backend();
                let msg = request("s", MSG_DYNRT_LIST_FNS_REQUEST, entity_map! {}, JupyterChannel::Shell);
                let frames = run(&backend, msg, &plain_ctx());
                let reply = frames
                    .iter()
                    .find(|m| m.header.msg_type == MSG_DYNRT_LIST_FNS_REPLY)?;
                let fns = reply.content.get(DYNRT_FNS)?;
                let fns = match fns.reflect_ref() {
                    dyn_rt_reflect::ReflectRef::Sequence(seq) => seq
                        .reflect_iter()
                        .filter_map(|v| v.reflect_scalar_string())
                        .collect::<Vec<_>>(),
                    _ => return Some("fns not a sequence".to_string()),
                };
                if fns != vec!["add".to_string(), "shout".to_string()] {
                    return Some(format!("fns = {fns:?}"));
                }
                None
            },
        },
        FnCase {
            test_title: Some("unsupported shell message → explicit UnsupportedMessage error".to_string()),
            check: || {
                let backend = test_backend();
                let sink = Collect::new();
                let msg = request("s", MSG_COMPLETE_REQUEST, entity_map! {}, JupyterChannel::Shell);
                match block_on(backend.handle_request(msg, &plain_ctx(), &sink)) {
                    Err(KernelBackendError::UnsupportedMessage(t)) if t == MSG_COMPLETE_REQUEST => None,
                    other => Some(format!("expected UnsupportedMessage, got {other:?}")),
                }
            },
        },
    ];
    let mut report = TestReport::new(
        "fn_backend_cases",
        "FnKernelBackend: pure KernelBackend over an fn registry (src/adapters/kernel/fn_backend.rs)",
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
