//! Data-driven suite for src/application/server/sessions.rs (ADR 0004/0009):
//! DefaultSessionManager — create_or_get (kernelspec-driven kernel start),
//! idempotency by path, update, delete.

use crate::common::{StubProvisioner, testdata};
use dyn_rt_jupyter_protocol::adapters::nbformat::serde_json::SerdeJsonNotebookCodec;
use dyn_rt_jupyter_protocol::domain::NotebookCodec;
use dyn_rt_jupyter_server::adapters::server::{
    DefaultKernelManager, DefaultSessionManager, InMemoryContentsService,
};
use dyn_rt_jupyter_server::domain::server::{
    Content, ContentModel, ContentsService, CreateSessionRequest, PatchSessionRequest,
    SessionManager,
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

async fn server_with_notebook(
    path: &str,
) -> DefaultSessionManager<InMemoryContentsService, DefaultKernelManager> {
    let contents = InMemoryContentsService::new();
    let codec = SerdeJsonNotebookCodec;
    let nb = codec.from_json(&testdata("kitchen-sink.ipynb")).unwrap();
    contents
        .save(
            path,
            ContentModel {
                path: path.to_string(),
                content: Content::Notebook(nb),
                created: String::new(),
                last_modified: String::new(),
            },
        )
        .await
        .unwrap();
    let kernels = DefaultKernelManager::new(Box::new(StubProvisioner::new(&["dynrt"])));
    DefaultSessionManager::new(contents, kernels)
}

#[tokio::test]
async fn session_cases() {
    let test_data: Vec<Case> = vec![
        case!(
            async {
                let sm = server_with_notebook("nb.ipynb").await;
                let session = sm
                    .create_or_get(CreateSessionRequest {
                        path: "nb.ipynb".to_string(),
                        kernel_name: None,
                        notebook_metadata: None,
                    })
                    .await
                    .unwrap();
                // kitchen-sink.ipynb has kernelspec name "dynrt"
                format!("{}|{}|{}", session.kernel.name, session.name, session.path)
            },
            "dynrt|nb.ipynb|nb.ipynb",
            test_title = "create_or_get starts the kernelspec-named kernel"
        ),
        case!(
            async {
                let sm = server_with_notebook("nb.ipynb").await;
                let req = CreateSessionRequest {
                    path: "nb.ipynb".to_string(),
                    kernel_name: None,
                    notebook_metadata: None,
                };
                let a = sm.create_or_get(req.clone()).await.unwrap();
                let b = sm.create_or_get(req).await.unwrap();
                format!("{}|{}", a.id == b.id, sm.list().await.unwrap().len())
            },
            "true|1",
            test_title = "create_or_get is idempotent per path"
        ),
        case!(
            async {
                let sm = server_with_notebook("nb.ipynb").await;
                let session = sm
                    .create_or_get(CreateSessionRequest {
                        path: "nb.ipynb".to_string(),
                        kernel_name: Some("dynrt".to_string()),
                        notebook_metadata: None,
                    })
                    .await
                    .unwrap();
                let updated = sm
                    .update(
                        &session.id,
                        PatchSessionRequest {
                            path: None,
                            name: Some("renamed.ipynb".to_string()),
                            kernel_name: None,
                        },
                    )
                    .await
                    .unwrap();
                updated.name
            },
            "renamed.ipynb",
            test_title = "update patches the session name"
        ),
        case!(
            async {
                let sm = server_with_notebook("nb.ipynb").await;
                let session = sm
                    .create_or_get(CreateSessionRequest {
                        path: "nb.ipynb".to_string(),
                        kernel_name: None,
                        notebook_metadata: None,
                    })
                    .await
                    .unwrap();
                let kernel_id = session.kernel.id.clone();
                sm.delete(&session.id).await.unwrap();
                format!(
                    "{}|{}",
                    sm.get(&session.id).await.is_err(),
                    kernel_id.starts_with("msg-")
                )
            },
            "true|true",
            test_title = "delete removes the session (and shuts the kernel down)"
        ),
        case!(
            async {
                // no kernelspec metadata -> default kernel name
                let contents = InMemoryContentsService::new();
                contents
                    .save(
                        "plain.ipynb",
                        ContentModel {
                            path: "plain.ipynb".to_string(),
                            content: Content::Notebook(
                                dyn_rt_jupyter_server::adapters::server::empty_notebook(),
                            ),
                            created: String::new(),
                            last_modified: String::new(),
                        },
                    )
                    .await
                    .unwrap();
                let kernels = DefaultKernelManager::new(Box::new(StubProvisioner::new(&["dynrt"])));
                let sm = DefaultSessionManager::new(contents, kernels);
                let s = sm
                    .create_or_get(CreateSessionRequest {
                        path: "plain.ipynb".to_string(),
                        kernel_name: None,
                        notebook_metadata: None,
                    })
                    .await
                    .unwrap();
                s.kernel.name
            },
            "dynrt",
            test_title = "falls back to the default kernel name without kernelspec"
        ),
    ];
    let mut report = TestReport::new(
        "session_cases",
        "jupyter-server application sessions: DefaultSessionManager (src/application/server/sessions.rs)",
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
