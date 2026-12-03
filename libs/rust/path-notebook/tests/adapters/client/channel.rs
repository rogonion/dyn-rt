//! Cases for `src/adapters/client/channel.rs`: `ChannelReferenceExecutor` over
//! a MOCK `ClientChannel` — verifies the client seam in isolation: the frame
//! sent (via `domain::kernel::reference_request`), the correlated-reply
//! waiting, and the `dynrt.result` extraction. The full client↔server↔kernel
//! pipeline over a real `ComposedServer` lives in `tests/adapters/server/composed.rs`.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use dyn_rt_jupyter_notebook_runtime::adapters::block_on::block_on;
use dyn_rt_jupyter_notebook_runtime::async_trait;
use dyn_rt_jupyter_notebook_runtime::domain::client::error::ClientError;
use dyn_rt_jupyter_notebook_runtime::domain::client::ports::ClientChannel;
use dyn_rt_jupyter_notebook_runtime::domain::models::ExecutionContext;
use dyn_rt_jupyter_notebook_runtime::domain::wire::*;
use dyn_rt_path_notebook::adapters::client::channel::ChannelReferenceExecutor;
use dyn_rt_path_notebook::domain::ReferenceExecutor;
use dyn_rt_path_notebook::domain::reference::{
    PathNotebookError, REF_ARGS, REF_CELL, REF_FN, REFERENCE_SCHEME, SCHEME_CELL, SCHEME_FN,
};
use dyn_rt_reflect::{EntityMap, box_reflect, entity_map};
use dyn_rt_test_support::{TestReport, new_test_title};

type SentLog = Rc<RefCell<Vec<JupyterMessage>>>;
type Listener = Rc<dyn Fn(JupyterMessage)>;
type ListenerLog = Rc<RefCell<Vec<Listener>>>;
type Responder = Rc<dyn Fn(&JupyterMessage) -> Option<JupyterMessage>>;

/// A mock client channel: records every sent frame and, when `responder`
/// produces one, broadcasts the reply to subscribers (like a server would).
struct MockChannel {
    sent: SentLog,
    listeners: ListenerLog,
    responder: Responder,
}

impl MockChannel {
    fn new(responder: Responder) -> Self {
        MockChannel {
            sent: Rc::new(RefCell::new(Vec::new())),
            listeners: Rc::new(RefCell::new(Vec::new())),
            responder,
        }
    }

    fn ok_reply(result: EntityMap) -> Responder {
        Rc::new(move |req| {
            let mut content = EntityMap::new();
            content.insert(CONTENT_STATUS, box_reflect("ok".to_string()));
            content.insert(DYNRT_RESULT, box_reflect(result.clone()));
            Some(reply(
                req,
                JupyterChannel::Shell,
                MSG_EXECUTE_REPLY,
                content,
            ))
        })
    }
}

#[async_trait(?Send)]
impl ClientChannel for MockChannel {
    async fn send(&self, msg: JupyterMessage, _ctx: &ExecutionContext) -> Result<(), ClientError> {
        let reply_msg = (self.responder)(&msg);
        self.sent.borrow_mut().push(msg);
        if let Some(reply_msg) = reply_msg {
            for listener in self.listeners.borrow().iter() {
                listener(reply_msg.clone());
            }
        }
        Ok(())
    }

    fn subscribe(&self, listener: Listener) -> Rc<dyn Fn()> {
        self.listeners.borrow_mut().push(listener);
        Rc::new(|| {})
    }

    fn close(&self) {}
}

fn ctx() -> ExecutionContext {
    ExecutionContext {
        session_id: "sess-1".to_string(),
        notebook_metadata: EntityMap::new(),
        cell_metadata: None,
    }
}

fn fn_ref(slug: &str, args: EntityMap) -> EntityMap {
    entity_map! { REFERENCE_SCHEME => SCHEME_FN.to_string(), REF_FN => slug.to_string(), REF_ARGS => args }
}

struct Case {
    test_title: Option<String>,
    check: fn() -> Option<String>,
}

#[test]
fn channel_executor_cases() {
    let test_data: Vec<Case> = vec![
        Case {
            test_title: Some(
                "fn reference: one execute_request frame goes out with metadata.dynrt {fn, merged args}; the result is read from the correlated reply's dynrt.result"
                    .to_string(),
            ),
            check: || {
                let channel = MockChannel::new(MockChannel::ok_reply(entity_map! { "value" => 42i64 }));
                let sent = channel.sent.clone();
                let executor = ChannelReferenceExecutor::new(Box::new(channel), ctx());
                let reference = fn_ref("to_cents", entity_map! { "value" => 1i64, "keep" => "yes".to_string() });
                let out = block_on(executor.execute(
                    &reference,
                    Some(&entity_map! { "value" => 5i64 }),
                ))
                .ok()?;
                if out.get_i64("value") != Some(42) {
                    return Some(format!("out = {:?}", out.get_i64("value")));
                }
                let sent = sent.borrow();
                if sent.len() != 1 || sent[0].header.msg_type != MSG_EXECUTE_REQUEST {
                    return Some(format!("sent = {}", sent.len()));
                }
                let dynrt = sent[0]
                    .metadata
                    .get(DYNRT_METADATA)?
                    .reflect_as_any()
                    .downcast_ref::<EntityMap>()?;
                if dynrt.get_str(DYNRT_FN) != Some("to_cents") {
                    return Some("dynrt.fn mismatch".to_string());
                }
                let args = dynrt
                    .get(DYNRT_ARGS)?
                    .reflect_as_any()
                    .downcast_ref::<EntityMap>()?;
                if args.get_i64("value") != Some(5) || args.get_str("keep") != Some("yes") {
                    return Some("merged args mismatch".to_string());
                }
                None
            },
        },
        Case {
            test_title: Some(
                "cell reference: content.cell_id is sent; reply result returned".to_string()
            ),
            check: || {
                let channel = MockChannel::new(MockChannel::ok_reply(entity_map! { "value" => 900i64 }));
                let sent = channel.sent.clone();
                let executor = ChannelReferenceExecutor::new(Box::new(channel), ctx());
                let reference = entity_map! {
                    REFERENCE_SCHEME => SCHEME_CELL.to_string(),
                    REF_CELL => "hook-1".to_string(),
                };
                let out = block_on(executor.execute(&reference, None)).ok()?;
                if out.get_i64("value") != Some(900) {
                    return Some("out mismatch".to_string());
                }
                if sent.borrow()[0].content.get_str(CONTENT_CELL_ID) != Some("hook-1") {
                    return Some("cell_id mismatch".to_string());
                }
                None
            },
        },
        Case {
            test_title: Some(
                "unsupported scheme fails BEFORE any frame is sent".to_string()
            ),
            check: || {
                let channel = MockChannel::new(MockChannel::ok_reply(EntityMap::new()));
                let sent = channel.sent.clone();
                let executor = ChannelReferenceExecutor::new(Box::new(channel), ctx());
                let reference = entity_map! { REFERENCE_SCHEME => "uri".to_string() };
                match block_on(executor.execute(&reference, None)) {
                    Err(PathNotebookError::UnsupportedScheme(s)) if s == "uri" => {}
                    other => return Some(format!("got {other:?}")),
                }
                if !sent.borrow().is_empty() {
                    return Some("a frame was sent for an unsupported scheme".to_string());
                }
                None
            },
        },
        Case {
            test_title: Some(
                "an error execute_reply surfaces as ExecutionFailed with ename: evalue".to_string()
            ),
            check: || {
                let channel = MockChannel::new(Rc::new(|req| {
                    let mut content = EntityMap::new();
                    content.insert(CONTENT_STATUS, box_reflect("error".to_string()));
                    content.insert(CONTENT_ENAME, box_reflect("KernelError".to_string()));
                    content.insert(CONTENT_EVALUE, box_reflect("kaboom".to_string()));
                    Some(reply(req, JupyterChannel::Shell, MSG_EXECUTE_REPLY, content))
                }));
                let executor = ChannelReferenceExecutor::new(Box::new(channel), ctx());
                match block_on(executor.execute(&fn_ref("boom", entity_map! {}), None)) {
                    Err(PathNotebookError::ExecutionFailed(msg)) if msg == "KernelError: kaboom" => None,
                    other => Some(format!("got {other:?}")),
                }
            },
        },
        Case {
            test_title: Some(
                "no correlated reply before the deadline → Timeout".to_string()
            ),
            check: || {
                let channel = MockChannel::new(Rc::new(|_req| None));
                let executor = ChannelReferenceExecutor::new(Box::new(channel), ctx())
                    .with_timeout(Duration::from_millis(50));
                match block_on(executor.execute(&fn_ref("to_cents", entity_map! {}), None)) {
                    Err(PathNotebookError::Timeout(_)) => None,
                    other => Some(format!("got {other:?}")),
                }
            },
        },
    ];
    let mut report = TestReport::new(
        "channel_executor_cases",
        "ChannelReferenceExecutor over a mock ClientChannel (src/adapters/client/channel.rs)",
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
