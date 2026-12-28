//! Data-driven suite for src/adapters/client/default_client.rs (ADR 0004/0009):
//! DefaultJupyterClient high-level calls over the in-process transport.

use crate::common::{StubProvisioner, testdata};
use dyn_rt_jupyter_client::DefaultJupyterClient;
use dyn_rt_jupyter_client::adapters::client::inprocess::InProcessTransport;
use dyn_rt_jupyter_client::domain::client::Client;
use dyn_rt_jupyter_protocol::adapters::nbformat::serde_json::SerdeJsonNotebookCodec;
use dyn_rt_jupyter_protocol::domain::{NotebookCodec, msg};
use dyn_rt_jupyter_server::adapters::server::default_server::DefaultJupyterServer;
use dyn_rt_jupyter_server::domain::server::{Content, ContentModel};
use std::future::Future;
use std::pin::Pin;

use dyn_rt_test_support::{TestReport, new_test_title};

/// Drives a client through the COMPOSITE `Client` port only — proving any
/// `C: Client` gets the high-level flows (open_session + execute).
async fn drive_via_client_port<C: Client>(client: &C) -> String {
    let session = client.open_session("demo.ipynb", None).await.unwrap();
    let outcome = client
        .execute(&session.kernel.id, "# hi", "cell-1", &session.id)
        .await
        .unwrap();
    format!(
        "{}|{}|{}",
        session.kernel.name,
        outcome.reply.envelope.header.msg_type,
        outcome
            .outputs
            .iter()
            .filter(|m| m.envelope.header.msg_type == msg::STREAM)
            .count()
    )
}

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

async fn client_with_notebook() -> DefaultJupyterClient<InProcessTransport> {
    let server = DefaultJupyterServer::new(Box::new(StubProvisioner::new(&["dynrt"])));
    let transport = InProcessTransport::new(server);
    let client = DefaultJupyterClient::new(transport, "client-session", "tester");
    let codec = SerdeJsonNotebookCodec;
    let nb = codec.from_json(&testdata("kitchen-sink.ipynb")).unwrap();
    client
        .save_contents(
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
    client
}

#[tokio::test]
async fn client_cases() {
    let test_data: Vec<Case> = vec![
        case!(
            async {
                let client = client_with_notebook().await;
                let session = client.open_session("demo.ipynb", None).await.unwrap();
                format!(
                    "{}|{}|{}",
                    session.kernel.name,
                    session.path,
                    client.list_sessions().await.unwrap().len()
                )
            },
            "dynrt|demo.ipynb|1",
            test_title = "open_session starts the kernelspec kernel and lists the session"
        ),
        case!(
            async {
                let client = client_with_notebook().await;
                let session = client.open_session("demo.ipynb", None).await.unwrap();
                let info = client.kernel_info(&session.kernel.id).await.unwrap();
                format!(
                    "{}|{}",
                    info.envelope.header.msg_type,
                    info.envelope
                        .content
                        .reflect_stable_string()
                        .contains("stub-kernel")
                )
            },
            "kernel_info_reply|true",
            test_title = "kernel_info over direct dispatch"
        ),
        case!(
            async {
                let client = client_with_notebook().await;
                let session = client.open_session("demo.ipynb", None).await.unwrap();
                let outcome = client
                    .execute(&session.kernel.id, "# hello\n", "code-0002", &session.id)
                    .await
                    .unwrap();
                let kinds: Vec<String> = outcome
                    .outputs
                    .iter()
                    .map(|m| format!("{}:{}", m.channel.as_str(), m.envelope.header.msg_type))
                    .collect();
                format!(
                    "{:?}|{}|{}",
                    kinds,
                    outcome.reply.envelope.header.msg_type,
                    outcome.reply.envelope.parent_header.is_some()
                )
            },
            "[\"iopub:status\", \"iopub:stream\", \"iopub:status\"]|execute_reply|true",
            test_title = "execute over a channel: busy/stream/idle broadcasts + execute_reply"
        ),
        case!(
            async {
                let client = client_with_notebook().await;
                let model = client.get_contents("demo.ipynb", true).await.unwrap();
                match model.content {
                    Content::Notebook(nb) => format!("{}", nb.cell_count()),
                    _ => "not notebook".to_string(),
                }
            },
            "3",
            test_title = "get_contents reads back the saved notebook"
        ),
        case!(
            async {
                let client = client_with_notebook().await;
                client.checkpoint("demo.ipynb").await.unwrap();
                let specs = client.kernel_specs().await.unwrap();
                format!("{}|{}", specs.len(), specs[0].name)
            },
            "1|dynrt",
            test_title = "checkpoint + kernel_specs through the client"
        ),
        case!(
            async {
                let client = client_with_notebook().await;
                let session = client.open_session("demo.ipynb", None).await.unwrap();
                let kernel_id = session.kernel.id.clone();
                client.interrupt(&kernel_id).await.unwrap();
                client.shutdown(&kernel_id).await.unwrap();
                format!("{}", client.list_kernels().await.unwrap().is_empty())
            },
            "true",
            test_title = "interrupt + shutdown kernel through the client"
        ),
        case!(
            async {
                let client = client_with_notebook().await;
                let session = client.open_session("demo.ipynb", None).await.unwrap();
                client.close_session(&session.id).await.unwrap();
                format!(
                    "{}|{}",
                    client.list_sessions().await.unwrap().is_empty(),
                    msg::EXECUTE_REQUEST
                )
            },
            "true|execute_request",
            test_title = "close_session removes the session"
        ),
        case!(
            async {
                let client = client_with_notebook().await;
                drive_via_client_port(&client).await
            },
            "dynrt|execute_reply|1",
            test_title = "composite Client port: open_session + execute drive any C: Client (stub kernel streamed once)"
        ),
    ];
    let mut report = TestReport::new(
        "client_cases",
        "jupyter-client application client: DefaultJupyterClient over InProcessTransport (src/adapters/client/default_client.rs)",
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
