//! Data-driven suite for src/domain/server (ADR 0004/0009): model shapes and
//! port object safety.

use dyn_rt_jupyter_protocol::application::execute_request;
use dyn_rt_jupyter_protocol::domain::msg;
use dyn_rt_jupyter_server::adapters::server::default_server::DefaultJupyterServer;
use dyn_rt_jupyter_server::domain::server::{
    Checkpoint, Content, ContentModel, CreateSessionRequest, ExecutionContext, KernelChannelBus,
    KernelInfo, KernelModel, KernelReply, KernelSpec, LanguageInfo, PatchSessionRequest, Server,
    SessionModel,
};
use dyn_rt_reflect::EntityMap;
use std::future::Future;
use std::pin::Pin;

use dyn_rt_test_support::{TestReport, new_test_title};

use crate::common::StubProvisioner;

/// Drives a server through the COMPOSITE `Server` port only — proving any
/// `S: Server` gets the composed flows (open_notebook_session + handle).
async fn drive_via_server_port<S: Server>(server: &S) -> String {
    server
        .save(
            "demo.ipynb",
            ContentModel {
                path: String::new(),
                content: Content::Notebook(dyn_rt_jupyter_server::empty_notebook()),
                created: String::new(),
                last_modified: String::new(),
            },
        )
        .await
        .unwrap();
    let session = server
        .open_notebook_session("demo.ipynb", None)
        .await
        .unwrap();
    let reply = server
        .handle(
            &session.kernel.id,
            execute_request("# hi", "cell-1", "s1", "tester"),
            &ExecutionContext::default(),
        )
        .await
        .unwrap();
    format!(
        "{}|{}|{}",
        session.kernel.name,
        reply.reply.unwrap().envelope.header.msg_type,
        reply
            .broadcasts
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

#[tokio::test]
async fn domain_server_cases() {
    let test_data: Vec<Case> = vec![
        case!(
            async {
                let info = KernelInfo {
                    protocol_version: "5.4".to_string(),
                    implementation: "k".to_string(),
                    language_info: LanguageInfo {
                        name: "markdown".to_string(),
                        version: "5.4".to_string(),
                        mimetype: "text/markdown".to_string(),
                        file_extension: ".md".to_string(),
                    },
                    banner: "b".to_string(),
                };
                format!(
                    "{}|{}|{}",
                    info.protocol_version, info.implementation, info.language_info.name
                )
            },
            "5.4|k|markdown",
            test_title = "KernelInfo/LanguageInfo shapes"
        ),
        case!(
            async {
                let spec = KernelSpec {
                    name: "dynrt".to_string(),
                    display_name: "dyn-rt".to_string(),
                    language: "markdown".to_string(),
                    metadata: EntityMap::new(),
                };
                let kernel = KernelModel {
                    id: "k1".to_string(),
                    name: spec.name.clone(),
                    last_activity: "now".to_string(),
                    execution_state: "idle".to_string(),
                    connections: 0,
                };
                let session = SessionModel {
                    id: "s1".to_string(),
                    path: "n.ipynb".to_string(),
                    name: "n.ipynb".to_string(),
                    kernel,
                };
                format!(
                    "{}|{}|{}",
                    session.id, session.kernel.name, session.kernel.execution_state
                )
            },
            "s1|dynrt|idle",
            test_title = "SessionModel embeds the KernelModel"
        ),
        case!(
            async {
                let req = CreateSessionRequest {
                    path: "n.ipynb".to_string(),
                    kernel_name: Some("dynrt".to_string()),
                    notebook_metadata: None,
                };
                let patch = PatchSessionRequest {
                    path: None,
                    name: Some("x".to_string()),
                    kernel_name: None,
                };
                format!(
                    "{}|{}",
                    req.kernel_name.as_deref().unwrap(),
                    patch.name.as_deref().unwrap()
                )
            },
            "dynrt|x",
            test_title = "CreateSessionRequest / PatchSessionRequest shapes"
        ),
        case!(
            async {
                let model = ContentModel {
                    path: "n.ipynb".to_string(),
                    content: Content::Directory(vec!["a.ipynb".to_string()]),
                    created: "t".to_string(),
                    last_modified: "t".to_string(),
                };
                let cp = Checkpoint {
                    id: "c1".to_string(),
                    last_modified: "t".to_string(),
                };
                match &model.content {
                    Content::Directory(entries) => format!("{}|{}", entries[0], cp.id),
                    _ => "wrong".to_string(),
                }
            },
            "a.ipynb|c1",
            test_title = "ContentModel directory + Checkpoint shapes"
        ),
        case!(
            async {
                let ctx = ExecutionContext {
                    session_id: "s1".to_string(),
                    notebook_metadata: None,
                    cell_metadata: None,
                };
                let reply = KernelReply::default();
                format!(
                    "{}|{}|{}",
                    ctx.session_id,
                    reply.reply.is_none(),
                    reply.broadcasts.is_empty()
                )
            },
            "s1|true|true",
            test_title = "ExecutionContext + default KernelReply"
        ),
        case!(
            async {
                // ports are object-safe: usable as trait objects
                fn assert_obj(_: &dyn dyn_rt_jupyter_server::domain::server::KernelProvisioner) {}
                let p: Box<dyn dyn_rt_jupyter_server::domain::server::KernelProvisioner> =
                    Box::new(crate::common::StubProvisioner::new(&["dynrt"]));
                assert_obj(p.as_ref());
                "ok".to_string()
            },
            "ok",
            test_title = "ports are object-safe (Box<dyn ...>)"
        ),
        case!(
            async {
                // KernelChannelBus holds the client->kernel sender and the
                // kernel->client receiver (two separate channels)
                let (in_tx, in_rx) = std::sync::mpsc::channel();
                let (_out_tx, out_rx) = std::sync::mpsc::channel();
                let bus = KernelChannelBus {
                    incoming_tx: in_tx,
                    outgoing_rx: out_rx,
                };
                let msg = crate::common::kernel_info_request();
                let sent = bus.incoming_tx.send(msg).is_ok();
                format!(
                    "{}|{}|{}",
                    sent,
                    in_rx.try_recv().is_ok(),
                    bus.outgoing_rx.try_recv().is_err()
                )
            },
            "true|true|true",
            test_title = "KernelChannelBus holds the two mpsc ends"
        ),
        case!(
            async {
                let server = DefaultJupyterServer::new(Box::new(StubProvisioner::new(&["dynrt"])));
                drive_via_server_port(&server).await
            },
            "dynrt|execute_reply|1",
            test_title = "composite Server port: open_notebook_session + handle drive any S: Server (stub streamed once)"
        ),
    ];
    let mut report = TestReport::new(
        "domain_server_cases",
        "jupyter-server domain server: models + port object safety (src/domain/server/)",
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
