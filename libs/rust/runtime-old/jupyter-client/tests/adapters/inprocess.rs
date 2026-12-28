//! Data-driven suite for src/adapters/client/inprocess.rs (ADR 0004/0009):
//! the InProcessTransport — port-method coverage against the composed server.

use crate::common::{StubProvisioner, testdata};
use dyn_rt_jupyter_client::adapters::client::inprocess::InProcessTransport;
use dyn_rt_jupyter_client::domain::client::ClientTransport;
use dyn_rt_jupyter_protocol::adapters::nbformat::serde_json::SerdeJsonNotebookCodec;
use dyn_rt_jupyter_protocol::domain::NotebookCodec;
use dyn_rt_jupyter_server::adapters::server::default_server::DefaultJupyterServer;
use dyn_rt_jupyter_server::domain::server::{Content, ContentModel, CreateSessionRequest};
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

#[test]
fn inprocess_transport_cases() {
    let test_data: Vec<Case> = vec![
        case!(
            || {
                let server = DefaultJupyterServer::new(Box::new(StubProvisioner::new(&["dynrt"])));
                let t = InProcessTransport::new(server);
                let untitled = t
                    .create_untitled("", Some("ipynb"), Some("notebook"))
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
            || {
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
                .unwrap();
                let renamed = t.rename_contents("m.ipynb", "m2.ipynb").unwrap();
                format!(
                    "{}|{}",
                    renamed.path,
                    t.get_contents("m.ipynb", true).is_err()
                )
            },
            "m2.ipynb|true",
            test_title = "save/rename/get via transport"
        ),
        case!(
            || {
                let server = DefaultJupyterServer::new(Box::new(StubProvisioner::new(&["dynrt"])));
                let t = InProcessTransport::new(server);
                let s = t
                    .create_session(CreateSessionRequest {
                        path: "x.ipynb".to_string(),
                        kernel_name: Some("dynrt".to_string()),
                        notebook_metadata: None,
                    })
                    .unwrap_err()
                    .to_string();
                format!("{}", s.contains("contents path not found"))
            },
            "true",
            test_title = "session for a missing notebook errors with the contents error"
        ),
        case!(
            || {
                let server = DefaultJupyterServer::new(Box::new(StubProvisioner::new(&["dynrt"])));
                let t = InProcessTransport::new(server);
                let k = t.start_kernel("dynrt").unwrap();
                let _bus = t.connect(&k.id).unwrap();
                let kernels = t.list_kernels().unwrap();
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
        let got = (case.run)();
        if got != case.expected {
            report.fail_case(format!("expected {:?}, got {:?}", case.expected, got));
        }
    }
    report.finish();
}
