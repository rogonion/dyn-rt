//! Data-driven suite for src/application/server/contents.rs (ADR 0004/0009):
//! the in-memory ContentsService — save/get/create/rename/delete/checkpoints.

use crate::common::testdata;
use dyn_rt_jupyter_protocol::adapters::nbformat::serde_json::SerdeJsonNotebookCodec;
use dyn_rt_jupyter_protocol::application::validate_notebook;
use dyn_rt_jupyter_protocol::domain::{NotebookCodec, nb};
use dyn_rt_jupyter_server::adapters::server::{InMemoryContentsService, empty_notebook};
use dyn_rt_jupyter_server::domain::server::{Content, ContentsService};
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
async fn contents_cases() {
    let test_data: Vec<Case> = vec![
        case!(
            async {
                let svc = InMemoryContentsService::new();
                let nb = empty_notebook();
                let model = dyn_rt_jupyter_server::domain::server::ContentModel {
                    path: "a.ipynb".to_string(),
                    content: Content::Notebook(nb),
                    created: String::new(),
                    last_modified: String::new(),
                };
                svc.save("a.ipynb", model).await.unwrap();
                let got = svc.get("a.ipynb", true).await.unwrap();
                format!("{}|{}", got.path, got.content_debug_len())
            },
            "a.ipynb|0",
            test_title = "save then get round-trips the notebook"
        ),
        case!(
            async {
                let svc = InMemoryContentsService::new();
                svc.get("missing.ipynb", true)
                    .await
                    .unwrap_err()
                    .to_string()
            },
            "contents path not found: missing.ipynb",
            test_title = "get on a missing path is NotFound"
        ),
        case!(
            async {
                let svc = InMemoryContentsService::new();
                let model = svc
                    .create_untitled("", Some("ipynb"), Some("notebook"))
                    .await
                    .unwrap();
                let ok = match &model.content {
                    Content::Notebook(nb) => validate_notebook(nb).is_ok(),
                    _ => false,
                };
                format!("{}|{ok}", model.path)
            },
            "untitled.ipynb|true",
            test_title = "create_untitled ipynb yields a valid empty notebook"
        ),
        case!(
            async {
                let svc = InMemoryContentsService::new();
                let codec = SerdeJsonNotebookCodec;
                let nb = codec.from_json(&testdata("minimal.ipynb")).unwrap();
                svc.save(
                    "n.ipynb",
                    dyn_rt_jupyter_server::domain::server::ContentModel {
                        path: "n.ipynb".to_string(),
                        content: Content::Notebook(nb),
                        created: String::new(),
                        last_modified: String::new(),
                    },
                )
                .await
                .unwrap();
                let renamed = svc.rename("n.ipynb", "m.ipynb").await.unwrap();
                let old_gone = svc.get("n.ipynb", true).await.is_err();
                let cells = match svc.get("m.ipynb", true).await.unwrap().content {
                    Content::Notebook(nb) => nb.cell_count(),
                    _ => 0,
                };
                format!("{}|{}|{}", renamed.path, old_gone, cells)
            },
            "m.ipynb|true|1",
            test_title = "rename moves the entry; fixture loads with 1 cell"
        ),
        case!(
            async {
                let svc = InMemoryContentsService::new();
                svc.save(
                    "x.txt",
                    dyn_rt_jupyter_server::domain::server::ContentModel {
                        path: "x.txt".to_string(),
                        content: Content::Text("hello".to_string()),
                        created: String::new(),
                        last_modified: String::new(),
                    },
                )
                .await
                .unwrap();
                let cp = svc.create_checkpoint("x.txt").await.unwrap();
                // mutate, then restore
                svc.save(
                    "x.txt",
                    dyn_rt_jupyter_server::domain::server::ContentModel {
                        path: "x.txt".to_string(),
                        content: Content::Text("changed".to_string()),
                        created: String::new(),
                        last_modified: String::new(),
                    },
                )
                .await
                .unwrap();
                svc.restore_checkpoint("x.txt", &cp.id).await.unwrap();
                match svc.get("x.txt", true).await.unwrap().content {
                    Content::Text(t) => t,
                    _ => "not text".to_string(),
                }
            },
            "hello",
            test_title = "checkpoint/restore returns the snapshot"
        ),
        case!(
            async {
                let svc = InMemoryContentsService::new();
                svc.save(
                    "d.txt",
                    dyn_rt_jupyter_server::domain::server::ContentModel {
                        path: "d.txt".to_string(),
                        content: Content::Text("x".to_string()),
                        created: String::new(),
                        last_modified: String::new(),
                    },
                )
                .await
                .unwrap();
                svc.delete("d.txt").await.unwrap();
                format!("{}", svc.get("d.txt", true).await.is_err())
            },
            "true",
            test_title = "delete removes the path"
        ),
        case!(
            async {
                let nb = empty_notebook();
                format!("{}", nb.map().get(nb::CELLS).is_some())
            },
            "true",
            test_title = "empty_notebook has a cells sequence"
        ),
    ];
    let mut report = TestReport::new(
        "contents_cases",
        "jupyter-server application contents: InMemoryContentsService (src/application/server/contents.rs)",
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

// small helper so the round-trip case can render the content compactly
trait ContentDebugLen {
    fn content_debug_len(&self) -> usize;
}
impl ContentDebugLen for dyn_rt_jupyter_server::domain::server::ContentModel {
    fn content_debug_len(&self) -> usize {
        match &self.content {
            Content::Notebook(nb) => nb.cell_count(),
            Content::Text(t) => t.len(),
            Content::Directory(d) => d.len(),
        }
    }
}
