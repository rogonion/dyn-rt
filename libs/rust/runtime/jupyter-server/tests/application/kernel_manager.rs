//! Data-driven suite for src/application/server/kernel_manager.rs (ADR 0004/0009):
//! DefaultKernelManager — start/list/get/interrupt/restart/shutdown, channel
//! connect, and dispatch (busy/idle wrapping, kernel_info auto-reply).

use crate::common::{StubProvisioner, execute_request, kernel_info_request, test_ctx};
use dyn_rt_jupyter_protocol::domain::msg;
use dyn_rt_jupyter_server::application::server::DefaultKernelManager;
use dyn_rt_jupyter_server::domain::server::KernelManager;
use dyn_rt_test_support::{TestReport, new_test_title};

struct Case {
    test_title: Option<String>,
    run: fn() -> String,
    expected: &'static str,
}

macro_rules! case {
    ($run:expr, $expected:expr $(, test_title = $title:expr)?) => {
        Case {
            test_title: None $(.or(Some($title.to_string())))?,
            run: $run,
            expected: $expected,
        }
    };
}

fn manager() -> DefaultKernelManager {
    DefaultKernelManager::new(Box::new(StubProvisioner::new(&["dynrt", "stub"])))
}

#[test]
fn kernel_manager_cases() {
    let test_data: Vec<Case> = vec![
        case!(
            || {
                let m = manager();
                let k = m.start_kernel("dynrt", None).unwrap();
                format!(
                    "{}|{}|{}",
                    k.name,
                    k.execution_state,
                    m.list_kernels().unwrap().len()
                )
            },
            "dynrt|idle|1",
            test_title = "start_kernel registers an idle kernel"
        ),
        case!(
            || {
                let m = manager();
                m.start_kernel("nope", None).unwrap_err().to_string()
            },
            "unknown kernel: nope",
            test_title = "provisioner rejects unknown kernel names"
        ),
        case!(
            || {
                let m = manager();
                let k = m.start_kernel("dynrt", None).unwrap();
                let ok =
                    m.get_kernel(&k.id).unwrap().id == k.id && m.get_kernel("missing").is_err();
                format!("{ok}")
            },
            "true",
            test_title = "get_kernel by id; missing id errors"
        ),
        case!(
            || {
                let m = manager();
                let k = m.start_kernel("dynrt", None).unwrap();
                let bus = m.connect_channels(&k.id).unwrap();
                drop(bus);
                format!("{}", m.get_kernel(&k.id).unwrap().connections)
            },
            "1",
            test_title = "connect_channels increments the connection count"
        ),
        case!(
            || {
                let m = manager();
                let k = m.start_kernel("dynrt", None).unwrap();
                let bus = m.connect_channels(&k.id).unwrap();
                let ctx = test_ctx("s1");
                // client sends an execute_request through the channel
                bus.incoming_tx.send(execute_request("# hi", "c1")).unwrap();
                let pending = m.poll_inbox(&k.id).unwrap();
                let reply = m
                    .dispatch(&k.id, pending.into_iter().next().unwrap(), &ctx)
                    .unwrap();
                // collect what the listener (bus.outgoing_rx) received
                let mut states = Vec::new();
                while let Ok(msg) = bus.outgoing_rx.try_recv() {
                    states.push(msg.envelope.header.msg_type.clone());
                }
                let reply_type = reply
                    .reply
                    .as_ref()
                    .map(|r| r.envelope.header.msg_type.clone());
                format!("{:?}|{:?}", states, reply_type)
            },
            "[\"status\", \"stream\", \"status\"]|Some(\"execute_reply\")",
            test_title = "execute flow: busy, stream output, idle broadcasts + execute_reply"
        ),
        case!(
            || {
                let m = manager();
                let k = m.start_kernel("dynrt", None).unwrap();
                let ctx = test_ctx("s1");
                let reply = m.dispatch(&k.id, kernel_info_request(), &ctx).unwrap();
                let r = reply.reply.unwrap();
                format!(
                    "{}|{}",
                    r.envelope.header.msg_type,
                    r.envelope.parent_header.is_some()
                )
            },
            "kernel_info_reply|true",
            test_title = "kernel_info_request is auto-answered with parent header"
        ),
        case!(
            || {
                let m = manager();
                let k = m.start_kernel("dynrt", None).unwrap();
                m.interrupt_kernel(&k.id).unwrap();
                m.restart_kernel(&k.id).unwrap();
                m.shutdown_kernel(&k.id).unwrap();
                format!(
                    "{}|{}",
                    m.get_kernel(&k.id).is_err(),
                    m.list_kernels().unwrap().is_empty()
                )
            },
            "true|true",
            test_title = "interrupt/restart/shutdown lifecycle; shutdown removes the kernel"
        ),
        case!(
            || {
                let m = manager();
                format!("{}", m.provisioner().list_specs().unwrap().len())
            },
            "2",
            test_title = "provisioner lists kernel specs"
        ),
        case!(
            || {
                let m = manager();
                let k = m.start_kernel("dynrt", None).unwrap();
                let ctx = test_ctx("s1");
                let req = execute_request("# x", "c1");
                let reply = m.dispatch(&k.id, req.clone(), &ctx).unwrap();
                let parent_ok = reply
                    .reply
                    .as_ref()
                    .unwrap()
                    .envelope
                    .parent_header
                    .as_ref()
                    .map(|h| h.msg_id == req.envelope.header.msg_id)
                    .unwrap_or(false);
                format!("{}|{}", parent_ok, msg::EXECUTE_REPLY)
            },
            "true|execute_reply",
            test_title = "execute_reply carries the request as parent header"
        ),
    ];
    let mut report = TestReport::new(
        "kernel_manager_cases",
        "jupyter-server application kernel_manager: DefaultKernelManager (src/application/server/kernel_manager.rs)",
    );
    for case in &test_data {
        report.begin_case(new_test_title!(case.test_title));
        let got = (case.run)();
        if got != case.expected {
            report.fail_case(format!("expected {:?}, got {:?}", case.expected, got));
        }
    }
    report.finish();
}
