//! Data-driven suite for src/adapters/kernel.rs (ADR 0004/0009): the
//! ServerKernelRouter + MdUriRouterKernelProvisioner (registry seeding from
//! spec metadata), and a full end-to-end flow — DefaultJupyterClient -> DefaultJupyterServer
//! -> DefaultMdUriRouterKernel (proxy) -> downstream server kernel (echo) — proving
//! proxied kernels are ordinary server kernels and that a uri-pattern-registered
//! spec is routed by the first directive's URI alone.

use dyn_rt_jupyter_client::DefaultJupyterClient;
use dyn_rt_jupyter_client::adapters::client::local::LocalTransport;
use dyn_rt_jupyter_protocol::adapters::nbformat::serde_json::SerdeJsonNotebookCodec;
use dyn_rt_jupyter_protocol::domain::NotebookCodec;
use dyn_rt_jupyter_server::domain::server::{Content, ContentModel, KernelProvisioner, KernelSpec};
use dyn_rt_md_uri_router_kernel::adapters::kernel::{
    MdUriRouterKernelProvisioner, compose_local_server,
};
use dyn_rt_reflect::entity_map;
use dyn_rt_test_support::{TestReport, new_test_title};
use std::future::Future;
use std::pin::Pin;

use crate::common::{EchoKernel, code_cell_of, content_str, kind_of, md_uri_router_kernel_fixture};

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

/// The provisioner serving the `dynrt` router spec plus the `echo` downstream
/// spec whose metadata declares `uri_patterns = ["dynrt://echo/**"]` (this also
/// seeds the shared registry).
fn provisioner() -> MdUriRouterKernelProvisioner {
    let provisioner = MdUriRouterKernelProvisioner::new();
    provisioner
        .register_kernel(
            KernelSpec {
                name: "echo".to_string(),
                display_name: "Echo".to_string(),
                language: "echo".to_string(),
                metadata: entity_map! {
                    "uri_patterns" => vec!["dynrt://echo/**".to_string()],
                    "formats" => vec!["toml".to_string()],
                },
            },
            || Box::new(EchoKernel),
        )
        .unwrap();
    provisioner
}

async fn client_with_notebook(fixture: &str, path: &str) -> DefaultJupyterClient<LocalTransport> {
    let server = compose_local_server(provisioner());
    let transport = LocalTransport::new(server);
    let client = DefaultJupyterClient::new(transport, "client-session", "tester");
    let codec = SerdeJsonNotebookCodec;
    let nb = codec
        .from_json(&md_uri_router_kernel_fixture(fixture))
        .unwrap();
    client
        .save_contents(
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
    client
}

#[tokio::test]
async fn provisioner_cases() {
    let test_data: Vec<Case> = vec![
        case!(
            async {
                let specs = provisioner().list_specs().unwrap();
                let names: Vec<&str> = specs.iter().map(|s| s.name.as_str()).collect();
                format!("{:?}", names)
            },
            "[\"dynrt\", \"echo\"]",
            test_title =
                "list_specs exposes the dynrt router spec plus registered downstream specs"
        ),
        case!(
            async {
                let provisioner = provisioner();
                let registry = provisioner.registry();
                let uri = match dyn_rt_uri::application::parse("dynrt://echo/run?op=run").unwrap() {
                    dyn_rt_uri::domain::UriReference::Absolute(u) => u,
                    _ => panic!(),
                };
                format!(
                    "find={:?} len={}",
                    registry.find(&uri, "toml"),
                    registry.len()
                )
            },
            "find=Some(\"echo\") len=1",
            test_title =
                "register_kernel seeds the shared registry from spec uri_patterns/formats metadata"
        ),
        case!(
            async {
                let provisioner = provisioner();
                provisioner
                    .launch("python3", None)
                    .await
                    .err()
                    .map(|e| e.to_string())
                    .unwrap_or_else(|| "no error".to_string())
            },
            "unknown kernel: python3",
            test_title = "launch rejects an unknown spec"
        ),
        case!(
            async {
                let provisioner = provisioner();
                provisioner
                    .launch("dynrt", None)
                    .await
                    .err()
                    .map(|e| e.to_string())
                    .unwrap_or_else(|| "no error".to_string())
            },
            "server adapter failed: md-uri-router-kernel provisioner has no router wired (use compose_local_server)",
            test_title = "launching the dynrt spec without a wired router errors clearly"
        ),
        case!(
            async {
                let provisioner = provisioner();
                let backend = provisioner.launch("echo", None).await.unwrap();
                backend.info().implementation
            },
            "echo-kernel",
            test_title =
                "launch of a registered downstream spec returns its KernelBackend directly"
        ),
        case!(
            async {
                let provisioner = MdUriRouterKernelProvisioner::new();
                provisioner
                    .register_kernel(
                        KernelSpec {
                            name: "bad".to_string(),
                            display_name: "Bad".to_string(),
                            language: "bad".to_string(),
                            metadata: entity_map! {
                                "uri_patterns" => vec!["1bad://x".to_string()],
                            },
                        },
                        || Box::new(EchoKernel),
                    )
                    .err()
                    .map(|e| e.to_string())
                    .unwrap_or_else(|| "no error".to_string())
            },
            "invalid uri pattern \"1bad://x\": invalid pattern scheme (expected scheme or '*'): \"1bad://x\"",
            test_title = "register_kernel with an invalid uri_pattern fails with InvalidPattern"
        ),
    ];
    let mut report = TestReport::new(
        "provisioner_cases",
        "md-uri-router-kernel adapters kernel: provisioner specs/launch/registry seeding (src/adapters/kernel.rs)",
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
async fn end_to_end_cases() {
    let test_data: Vec<Case> = vec![
        case!(
            async {
                let client = client_with_notebook("echo-by-uri.ipynb", "demo.ipynb").await;
                let session = client.open_session("demo.ipynb", None).await.unwrap();
                let (cell_id, code) = code_cell_of("echo-by-uri.ipynb");
                client
                    .execute(&session.kernel.id, &code, &cell_id, &session.id)
                    .await
                    .unwrap();
                // the downstream kernel is a normal server kernel: visible in /api/kernels
                let kernels = client.list_kernels().await.unwrap();
                let mut names: Vec<String> = kernels.iter().map(|k| k.name.clone()).collect();
                names.sort();
                format!("{}|{}", session.kernel.name, names.join(","))
            },
            "dynrt|dynrt,echo",
            test_title = "client executes a uri-directive cell: the router proxies to the echo server kernel, which appears in the kernel list"
        ),
        case!(
            async {
                let client = client_with_notebook("echo-by-uri.ipynb", "demo.ipynb").await;
                let session = client.open_session("demo.ipynb", None).await.unwrap();
                let (cell_id, code) = code_cell_of("echo-by-uri.ipynb");
                let outcome = client
                    .execute(&session.kernel.id, &code, &cell_id, &session.id)
                    .await
                    .unwrap();
                let mut kinds: Vec<String> = outcome.outputs.iter().map(kind_of).collect();
                kinds.sort();
                let stream_text = outcome
                    .outputs
                    .iter()
                    .find(|m| kind_of(m) == "iopub:stream")
                    .map(|m| content_str(m, "text"))
                    .unwrap_or_default();
                // the chain carries the random instance id — check shape, not value
                let stream_ok = stream_text
                    .starts_with("echo sees: payload = \"hello echo\" | stamps=1 chains=[")
                    && stream_text.ends_with("]\n");
                format!(
                    "{:?}|{}|{}|stream_ok={}",
                    kinds,
                    kind_of(&outcome.reply),
                    content_str(&outcome.reply, "status"),
                    stream_ok
                )
            },
            "[\"iopub:status\", \"iopub:status\", \"iopub:stream\"]|shell:execute_reply|ok|stream_ok=true",
            test_title = "end-to-end: routed by uri pattern; echo reads the stamped directive from the forwarded cell"
        ),
    ];
    let mut report = TestReport::new(
        "end_to_end_cases",
        "md-uri-router-kernel adapters kernel: DefaultJupyterClient -> DefaultJupyterServer -> router -> echo (src/adapters/kernel.rs)",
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
