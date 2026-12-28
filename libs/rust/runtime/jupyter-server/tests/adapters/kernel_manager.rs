//! Data-driven suite for src/application/server/kernel_manager.rs (ADR 0004/0009):
//! DefaultKernelManager — start/list/get/interrupt/restart/shutdown, channel
//! connect, and dispatch (busy/idle wrapping, kernel_info auto-reply).

use crate::common::{StubProvisioner, execute_request, kernel_info_request, test_ctx};
use dyn_rt_jupyter_protocol::domain::msg;
use dyn_rt_jupyter_server::adapters::server::DefaultKernelManager;
use dyn_rt_jupyter_server::domain::server::KernelManager;
use std::future::Future;
use std::pin::Pin;

use dyn_rt_test_support::{TestReport, new_test_title};

struct Case {
    test_title: Option<String>,
    run: Box<dyn Fn() -> Pin<Box<dyn Future<Output = String>>>>,
    expected: &'static str,
}

macro_rules! case {
    ($run:expr, $expected:expr $(, test_title = $title:expr)?) => {
        Case {
            test_title: None $(.or(Some($title.to_string())))?,
            run: Box::new(|| Box::pin($run)),
            expected: $expected,
        }
    };
}

async fn manager() -> DefaultKernelManager {
    DefaultKernelManager::new(Box::new(StubProvisioner::new(&["dynrt", "stub"])))
}

#[tokio::test]
async fn kernel_manager_cases() {
    let test_data: Vec<Case> = vec![
        case!(
            async {
                let m = manager().await;
                let k = m.start_kernel("dynrt", None).await.unwrap();
                format!(
                    "{}|{}|{}",
                    k.name,
                    k.execution_state,
                    m.list_kernels().await.unwrap().len()
                )
            },
            "dynrt|idle|1",
            test_title = "start_kernel registers an idle kernel"
        ),
        case!(
            async {
                let m = manager().await;
                m.start_kernel("nope", None).await.unwrap_err().to_string()
            },
            "unknown kernel: nope",
            test_title = "provisioner rejects unknown kernel names"
        ),
        case!(
            async {
                let m = manager().await;
                let k = m.start_kernel("dynrt", None).await.unwrap();
                let ok = m.get_kernel(&k.id).await.unwrap().id == k.id
                    && m.get_kernel("missing").await.is_err();
                format!("{ok}")
            },
            "true",
            test_title = "get_kernel by id; missing id errors"
        ),
        case!(
            async {
                let m = manager().await;
                let k = m.start_kernel("dynrt", None).await.unwrap();
                let bus = m.connect_channels(&k.id).await.unwrap();
                drop(bus);
                format!("{}", m.get_kernel(&k.id).await.unwrap().connections)
            },
            "1",
            test_title = "connect_channels increments the connection count"
        ),
        case!(
            async {
                let m = manager().await;
                let k = m.start_kernel("dynrt", None).await.unwrap();
                let bus = m.connect_channels(&k.id).await.unwrap();
                let ctx = test_ctx("s1");
                // client sends an execute_request through the channel
                bus.incoming_tx.send(execute_request("# hi", "c1")).unwrap();
                let pending = m.poll_inbox(&k.id).await.unwrap();
                let reply = m
                    .dispatch(&k.id, pending.into_iter().next().unwrap(), &ctx)
                    .await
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
            async {
                let m = manager().await;
                let k = m.start_kernel("dynrt", None).await.unwrap();
                let ctx = test_ctx("s1");
                let reply = m
                    .dispatch(&k.id, kernel_info_request(), &ctx)
                    .await
                    .unwrap();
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
            async {
                let m = manager().await;
                let k = m.start_kernel("dynrt", None).await.unwrap();
                m.interrupt_kernel(&k.id).await.unwrap();
                m.restart_kernel(&k.id).await.unwrap();
                m.shutdown_kernel(&k.id).await.unwrap();
                format!(
                    "{}|{}",
                    m.get_kernel(&k.id).await.is_err(),
                    m.list_kernels().await.unwrap().is_empty()
                )
            },
            "true|true",
            test_title = "interrupt/restart/shutdown lifecycle; shutdown removes the kernel"
        ),
        case!(
            async {
                let m = manager().await;
                format!("{}", m.provisioner().list_specs().unwrap().len())
            },
            "2",
            test_title = "provisioner lists kernel specs"
        ),
        case!(
            async {
                let m = manager().await;
                let k = m.start_kernel("dynrt", None).await.unwrap();
                let ctx = test_ctx("s1");
                let req = execute_request("# x", "c1");
                let reply = m.dispatch(&k.id, req.clone(), &ctx).await.unwrap();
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
        let got = (case.run)().await;
        if got != case.expected {
            report.fail_case(format!("expected {:?}, got {:?}", case.expected, got));
        }
    }
    report.finish();
}

#[tokio::test]
async fn dispatch_by_name_cases() {
    let test_data: Vec<Case> = vec![
        case!(
            async {
                let manager = manager().await;
                let reply = manager
                    .dispatch_by_name("stub", execute_request("x", "c1"), &test_ctx("s"))
                    .await
                    .unwrap();
                let again = manager
                    .dispatch_by_name("stub", execute_request("y", "c2"), &test_ctx("s"))
                    .await
                    .unwrap();
                let kernels = manager.list_kernels().await.unwrap();
                format!(
                    "{}|{}|{}",
                    reply.reply.as_ref().unwrap().envelope.header.msg_type,
                    again.reply.as_ref().unwrap().envelope.header.msg_type,
                    kernels.len()
                )
            },
            "execute_reply|execute_reply|1",
            test_title =
                "dispatch_by_name starts the kernel once and reuses it (one running kernel)"
        ),
        case!(
            async {
                let manager = manager().await;
                let first = manager.kernel_id_for_name("stub").await.unwrap();
                let second = manager.kernel_id_for_name("stub").await.unwrap();
                format!(
                    "{}|{}",
                    first == second,
                    manager.list_specs().unwrap().len()
                )
            },
            "true|2",
            test_title =
                "kernel_id_for_name is start-or-get; list_specs lists the provisioner's specs"
        ),
        case!(
            async {
                let manager = manager().await;
                manager
                    .dispatch_by_name("nope", execute_request("x", "c"), &test_ctx("s"))
                    .await
                    .err()
                    .map(|e| e.to_string())
                    .unwrap_or_else(|| "no error".to_string())
            },
            "unknown kernel: nope",
            test_title = "dispatch_by_name on an unknown spec is an UnknownKernel error"
        ),
        case!(
            async {
                let manager = manager().await;
                let first = manager.kernel_id_for_name("stub").await.unwrap();
                manager.shutdown_kernel(&first).await.unwrap();
                let second = manager.kernel_id_for_name("stub").await.unwrap();
                format!(
                    "{}|{}",
                    first != second,
                    manager.list_kernels().await.unwrap().len()
                )
            },
            "true|1",
            test_title =
                "shutdown removes the by-name entry: next dispatch_by_name starts a fresh kernel"
        ),
    ];
    let mut report = TestReport::new(
        "dispatch_by_name_cases",
        "jupyter-server application kernel_manager: start-or-get dispatch by spec name (src/application/server/kernel_manager.rs)",
    );
    for case in &test_data {
        report.begin_case(new_test_title!(case.test_title));
        let got = (case.run)().await;
        if got != case.expected {
            report.fail_case(format!("expected {:?}, got {:?}", case.expected, got));
        }
    }
    report.finish();
}
