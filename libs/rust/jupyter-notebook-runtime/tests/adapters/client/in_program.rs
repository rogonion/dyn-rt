//! Suite for the in-program client adapter (ADR 0004/0009):
//! src/adapters/client/in_program.rs — the client-face `KernelClient`/
//! `ClientChannel` ports driven over the callback seam against a kernel-face
//! backend, end to end: send execute_request, subscribe to frames, await the
//! correlated reply via the client-side `ReplyWaiter`.

use std::rc::Rc;
use std::time::Duration;

use dyn_rt_jupyter_notebook_runtime::adapters::block_on::block_on;
use dyn_rt_jupyter_notebook_runtime::adapters::client::{InProgramChannel, InProgramClient};
use dyn_rt_jupyter_notebook_runtime::adapters::kernel::fn_backend::FnKernelBackend;
use dyn_rt_jupyter_notebook_runtime::application::client::ReplyWaiter;
use dyn_rt_jupyter_notebook_runtime::application::message::request;
use dyn_rt_jupyter_notebook_runtime::domain::client::ports::{ClientChannel, KernelClient};
use dyn_rt_jupyter_notebook_runtime::domain::extensions::FnRegistry;
use dyn_rt_jupyter_notebook_runtime::domain::kernel::KernelBackend;
use dyn_rt_jupyter_notebook_runtime::domain::models::ExecutionContext;
use dyn_rt_jupyter_notebook_runtime::domain::wire::*;
use dyn_rt_jupyter_notebook_runtime::domain::wire::{DYNRT_ARGS, DYNRT_FN};
use dyn_rt_reflect::{EntityMap, box_reflect, entity_map};
use dyn_rt_test_support::{TestReport, new_test_title};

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
}

fn plain_ctx() -> ExecutionContext {
    ExecutionContext {
        session_id: "sess-1".to_string(),
        notebook_metadata: EntityMap::new(),
        cell_metadata: None,
    }
}

#[test]
fn in_program_client_cases() {
    let mut report = TestReport::new(
        "in_program_client_cases",
        "InProgramClient over the callback seam: send/subscribe/await_reply (src/adapters/client/in_program.rs)",
    );

    report.begin_case(new_test_title!(Some(
        "client sends execute_request, subscribes, and awaits the correlated execute_reply"
            .to_string()
    )));
    let backend_handle: Rc<dyn KernelBackend> = Rc::new(test_backend());
    // the client face attaches a channel; the channel is the in-program one
    let client = InProgramClient::new(backend_handle.clone(), plain_ctx());
    let boxed = block_on(client.connect_channels("dynrt-fn")).expect("channel");
    let channel = InProgramChannel::new(backend_handle, plain_ctx());
    drop(boxed);
    let log = channel.log();
    // subscribe before sending
    let seen = Rc::new(std::cell::RefCell::new(Vec::new()));
    let seen_clone = seen.clone();
    let _unsub = channel.subscribe(Rc::new(move |msg| {
        seen_clone.borrow_mut().push(msg.header.msg_type.clone());
    }));
    let mut req = request(
        "sess-1",
        MSG_EXECUTE_REQUEST,
        entity_map! { CONTENT_CODE => "add".to_string() },
        JupyterChannel::Shell,
    );
    req.metadata.insert(
        DYNRT_METADATA,
        box_reflect(entity_map! { DYNRT_FN => "add".to_string(), DYNRT_ARGS => entity_map!{ "a" => 4i64, "b" => 5i64 } }),
    );
    let req_id = req.header.msg_id.clone();
    let waiter = ReplyWaiter::new(log.clone());
    waiter.register(&req_id);
    block_on(channel.send(req, &plain_ctx())).expect("send ok");
    match waiter.wait_for_reply_type(&req_id, Some(MSG_EXECUTE_REPLY), Duration::from_secs(2)) {
        Some(reply_msg)
            if reply_msg.header.msg_type == MSG_EXECUTE_REPLY
                && reply_msg.content.get_str(CONTENT_STATUS) == Some("ok") =>
        {
            let types = seen.borrow().clone();
            if types.contains(&MSG_STATUS.to_string())
                && types.contains(&MSG_EXECUTE_RESULT.to_string())
            {
                report.pass(new_test_title!(None::<String>));
            } else {
                report.fail_case(format!("subscriber saw {types:?}"));
            }
        }
        other => report.fail_case(format!("reply = {other:?}")),
    }

    report.begin_case(new_test_title!(Some(
        "closed channel rejects sends".to_string()
    )));
    channel.close();
    let req2 = request(
        "sess-1",
        MSG_KERNEL_INFO_REQUEST,
        entity_map! {},
        JupyterChannel::Shell,
    );
    match block_on(channel.send(req2, &plain_ctx())) {
        Err(_) => report.pass(new_test_title!(None::<String>)),
        Ok(()) => report.fail_case("send on closed channel succeeded".to_string()),
    }

    report.finish();
}
