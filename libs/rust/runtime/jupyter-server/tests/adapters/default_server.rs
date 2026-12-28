//! Data-driven suite for src/adapters/server/default_server.rs (ADR 0004/0009):
//! the composed DefaultJupyterServer — full protocol flow: contents save -> session
//! create -> channel connect -> execute_request -> busy/stream/idle on the
//! channel + execute_reply.

use crate::common::{StubProvisioner, execute_request, test_ctx, testdata};
use dyn_rt_jupyter_protocol::adapters::nbformat::serde_json::SerdeJsonNotebookCodec;
use dyn_rt_jupyter_protocol::domain::{Channel, NotebookCodec, msg};
use dyn_rt_jupyter_server::adapters::server::default_server::DefaultJupyterServer;
use dyn_rt_jupyter_server::domain::server::{
    Content, ContentModel, ContentsService, CreateSessionRequest, KernelManager, SessionManager,
};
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

async fn server_with_kitchen_sink() -> (DefaultJupyterServer, String) {
    let server = DefaultJupyterServer::new(Box::new(StubProvisioner::new(&["dynrt"])));
    let codec = SerdeJsonNotebookCodec;
    let nb = codec.from_json(&testdata("kitchen-sink.ipynb")).unwrap();
    server
        .contents
        .save(
            "demo.ipynb",
            ContentModel {
                path: "demo.ipynb".to_string(),
                content: Content::Notebook(nb),
                created: String::new(),
                last_modified: String::new(),
            },
        )
        .await
        .unwrap();
    let session = server
        .sessions
        .create_or_get(CreateSessionRequest {
            path: "demo.ipynb".to_string(),
            kernel_name: None,
            notebook_metadata: None,
        })
        .await
        .unwrap();
    (server, session.kernel.id.clone())
}

#[tokio::test]
async fn default_server_cases() {
    let test_data: Vec<Case> = vec![
        case!(
            async {
                let (server, kernel_id) = server_with_kitchen_sink().await;
                format!(
                    "{}|{}",
                    server.kernels.get_kernel(&kernel_id).await.unwrap().name,
                    server.sessions.list().await.unwrap().len()
                )
            },
            "dynrt|1",
            test_title =
                "server composes contents+sessions+kernels: session starts the dynrt kernel"
        ),
        case!(
            async {
                let (server, kernel_id) = server_with_kitchen_sink().await;
                let bus = server.connect(&kernel_id).await.unwrap();
                let ctx = test_ctx("s1");
                // client sends execute_request through the channel
                let request =
                    execute_request("# hello\n\n```dynrt.args.json\n{}\n```\n", "code-0002");
                bus.incoming_tx.send(request.clone()).unwrap();
                let pending = server.kernels.poll_inbox(&kernel_id).await.unwrap();
                let reply = server
                    .handle_message(&kernel_id, pending.into_iter().next().unwrap(), &ctx)
                    .await
                    .unwrap();
                let mut seen = Vec::new();
                while let Ok(m) = bus.outgoing_rx.try_recv() {
                    seen.push(format!(
                        "{}:{}",
                        m.channel.as_str(),
                        m.envelope.header.msg_type
                    ));
                }
                let reply = reply.reply.unwrap();
                let parent_ok = reply
                    .envelope
                    .parent_header
                    .as_ref()
                    .map(|h| h.msg_id == request.envelope.header.msg_id)
                    .unwrap_or(false);
                format!(
                    "{:?}|{}|{}|{}",
                    seen,
                    reply.channel.as_str(),
                    reply.envelope.header.msg_type,
                    parent_ok
                )
            },
            "[\"iopub:status\", \"iopub:stream\", \"iopub:status\"]|shell|execute_reply|true",
            test_title = "full flow over the channel: busy -> stream -> idle, then execute_reply"
        ),
        case!(
            async {
                let (server, kernel_id) = server_with_kitchen_sink().await;
                let ctx = test_ctx("s1");
                let req = crate::common::kernel_info_request();
                let reply = server.handle_message(&kernel_id, req, &ctx).await.unwrap();
                let r = reply.reply.unwrap();
                let content = r.envelope.content.reflect_stable_string();
                format!(
                    "{}|{}",
                    r.envelope.header.msg_type,
                    content.contains("stub-kernel")
                )
            },
            "kernel_info_reply|true",
            test_title = "kernel_info_request over the composed server"
        ),
        case!(
            async {
                let (server, _kernel_id) = server_with_kitchen_sink().await;
                let model = server.contents.get("demo.ipynb", true).await.unwrap();
                match model.content {
                    Content::Notebook(nb) => format!("{}", nb.cell_count()),
                    _ => "not notebook".to_string(),
                }
            },
            "3",
            test_title = "notebook stored via the contents service reads back (3 cells)"
        ),
        case!(
            async {
                let (server, kernel_id) = server_with_kitchen_sink().await;
                server.kernels.shutdown_kernel(&kernel_id).await.unwrap();
                format!(
                    "{}",
                    server.kernels.list_kernels().await.unwrap().is_empty()
                )
            },
            "true",
            test_title = "shutdown_kernel through the composed server"
        ),
        case!(
            async {
                // channel type sanity: requests go shell, broadcasts come iopub
                format!("{}|{}", Channel::Shell.as_str(), msg::STATUS)
            },
            "shell|status",
            test_title = "channel/msg constants used by the flow"
        ),
    ];
    let mut report = TestReport::new(
        "default_server_cases",
        "jupyter-server adapter inprocess: composed DefaultJupyterServer full flow (src/adapters/server/default_server.rs)",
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
