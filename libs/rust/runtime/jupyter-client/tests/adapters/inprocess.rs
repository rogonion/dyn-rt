//! Data-driven suite for src/adapters/client/inprocess.rs (ADR 0004/0009):
//! the InProcessTransport — port-method coverage against the composed server.

use crate::common::{StubProvisioner, testdata};
use dyn_rt_jupyter_client::adapters::client::inprocess::InProcessTransport;
use dyn_rt_jupyter_client::domain::client::ClientTransport;
use dyn_rt_jupyter_protocol::adapters::nbformat::serde_json::SerdeJsonNotebookCodec;
use dyn_rt_jupyter_protocol::domain::NotebookCodec;
use dyn_rt_jupyter_server::adapters::server::default_server::DefaultJupyterServer;
use dyn_rt_jupyter_server::domain::server::{Content, ContentModel, CreateSessionRequest};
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

#[tokio::test]
async fn inprocess_transport_cases() {
    let test_data: Vec<Case> = vec![
        case!(
            async {
                let server = DefaultJupyterServer::new(Box::new(StubProvisioner::new(&["dynrt"])));
                let t = InProcessTransport::new(server);
                let untitled = t
                    .create_untitled("", Some("ipynb"), Some("notebook"))
                    .await
                    .unwrap();
                format!(
                    "{}|{}",
                    untitled.path,
                    matches!(untitled.content, Content::Notebook(_))
                )
            },
            "untitled.ipynb|true",
            test_title = "create_untitled via transport"
        ),
        case!(
            async {
                let server = DefaultJupyterServer::new(Box::new(StubProvisioner::new(&["dynrt"])));
                let t = InProcessTransport::new(server);
                let codec = SerdeJsonNotebookCodec;
                let nb = codec.from_json(&testdata("minimal.ipynb")).unwrap();
                t.save_contents(
                    "m.ipynb",
                    ContentModel {
                        path: "m.ipynb".to_string(),
                        content: Content::Notebook(nb),
                        created: String::new(),
                        last_modified: String::new(),
                    },
                )
                .await
                .unwrap();
                let renamed = t.rename_contents("m.ipynb", "m2.ipynb").await.unwrap();
                format!(
                    "{}|{}",
                    renamed.path,
                    t.get_contents("m.ipynb", true).await.is_err()
                )
            },
            "m2.ipynb|true",
            test_title = "save/rename/get via transport"
        ),
        case!(
            async {
                let server = DefaultJupyterServer::new(Box::new(StubProvisioner::new(&["dynrt"])));
                let t = InProcessTransport::new(server);
                let s = t
                    .create_session(CreateSessionRequest {
                        path: "x.ipynb".to_string(),
                        kernel_name: Some("dynrt".to_string()),
                        notebook_metadata: None,
                    })
                    .await
                    .unwrap_err()
                    .to_string();
                format!("{}", s.contains("contents path not found"))
            },
            "true",
            test_title = "session for a missing notebook errors with the contents error"
        ),
        case!(
            async {
                let server = DefaultJupyterServer::new(Box::new(StubProvisioner::new(&["dynrt"])));
                let t = InProcessTransport::new(server);
                let k = t.start_kernel("dynrt").await.unwrap();
                let _bus = t.connect(&k.id).await.unwrap();
                let kernels = t.list_kernels().await.unwrap();
                format!("{}|{}|{}", k.name, kernels.len(), kernels[0].connections)
            },
            "dynrt|1|1",
            test_title = "start_kernel + connect via transport (connection counted)"
        ),
    ];
    let mut report = TestReport::new(
        "inprocess_transport_cases",
        "jupyter-client adapter inprocess: ClientTransport over DefaultJupyterServer (src/adapters/client/inprocess.rs)",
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
