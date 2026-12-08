//! Data-driven suite for src/adapters/kernel.rs (ADR 0004/0009): the
//! ServerKernelRouter + MdRouterKernelProvisioner, and a full end-to-end flow —
//! JupyterClient -> InProcessServer -> MdRouterKernel (proxy) -> downstream server
//! kernel (echo) — proving proxied kernels are ordinary server kernels.

use dyn_rt_jupyter_client::adapters::client::inprocess::InProcessTransport;
use dyn_rt_jupyter_client::application::client::JupyterClient;
use dyn_rt_jupyter_protocol::adapters::nbformat::serde_json::SerdeJsonNotebookCodec;
use dyn_rt_jupyter_protocol::domain::NotebookCodec;
use dyn_rt_jupyter_server::domain::server::{Content, ContentModel, KernelProvisioner, KernelSpec};
use dyn_rt_md_router_kernel_old::adapters::kernel::{
    MdRouterKernelProvisioner, compose_in_process_server,
};
use dyn_rt_reflect::entity_map;
use dyn_rt_test_support::{TestReport, new_test_title};

use crate::common::{EchoKernel, code_cell_of, content_str, kind_of, md_router_kernel_fixture};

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

/// The composed server: provisioner serves the `dynrt` md-router-kernel proxy plus
/// the `echo` downstream kernel, router wired.
fn provisioner() -> MdRouterKernelProvisioner {
    let provisioner = MdRouterKernelProvisioner::new();
    provisioner.register_kernel(
        KernelSpec {
            name: "echo".to_string(),
            display_name: "Echo".to_string(),
            language: "echo".to_string(),
            metadata: entity_map! {
                "tags" => vec!["demo".to_string()],
            },
        },
        || Box::new(EchoKernel),
    );
    provisioner
}

fn client_with_notebook(fixture: &str, path: &str) -> JupyterClient<InProcessTransport> {
    let server = compose_in_process_server(provisioner());
    let transport = InProcessTransport::new(server);
    let client = JupyterClient::new(transport, "client-session", "tester");
    let codec = SerdeJsonNotebookCodec;
    let nb = codec.from_json(&md_router_kernel_fixture(fixture)).unwrap();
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
        .unwrap();
    client
}

#[test]
fn provisioner_cases() {
    let test_data: Vec<Case> = vec![
        case!(
            || {
                let specs = provisioner().list_specs().unwrap();
                let names: Vec<&str> = specs.iter().map(|s| s.name.as_str()).collect();
                format!("{:?}", names)
            },
            "[\"dynrt\", \"echo\"]",
            test_title =
                "list_specs exposes the md-router-kernel spec plus registered downstream specs"
        ),
        case!(
            || {
                let provisioner = provisioner();
                provisioner
                    .launch("python3", None)
                    .err()
                    .map(|e| e.to_string())
                    .unwrap_or_else(|| "no error".to_string())
            },
            "unknown kernel: python3",
            test_title = "launch rejects an unknown spec"
        ),
        case!(
            || {
                let provisioner = provisioner();
                provisioner
                    .launch("dynrt", None)
                    .err()
                    .map(|e| e.to_string())
                    .unwrap_or_else(|| "no error".to_string())
            },
            "server adapter failed: md-router-kernel provisioner has no router wired (use compose_in_process_server)",
            test_title =
                "launching the md-router-kernel spec without a wired router errors clearly"
        ),
        case!(
            || {
                let provisioner = provisioner();
                let backend = provisioner.launch("echo", None).unwrap();
                backend.info().implementation
            },
            "echo-kernel",
            test_title =
                "launch of a registered downstream spec returns its KernelBackend directly"
        ),
    ];
    let mut report = TestReport::new(
        "provisioner_cases",
        "md-router-kernel adapters kernel: MdRouterKernelProvisioner specs/launch (src/adapters/kernel.rs)",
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

#[test]
fn end_to_end_cases() {
    let test_data: Vec<Case> = vec![
        case!(
            || {
                let client = client_with_notebook("echo-by-name.ipynb", "demo.ipynb");
                let session = client.open_session("demo.ipynb", None).unwrap();
                let (cell_id, code) = code_cell_of("echo-by-name.ipynb");
                let outcome = client
                    .execute(&session.kernel.id, &code, &cell_id, &session.id)
                    .unwrap();
                let kinds: Vec<String> = outcome.outputs.iter().map(kind_of).collect();
                let stream_text = outcome
                    .outputs
                    .iter()
                    .find(|m| m.envelope.header.msg_type == "stream")
                    .map(|m| content_str(m, "text"))
                    .unwrap_or_default();
                format!(
                    "{:?}|{}|{}|{}",
                    kinds,
                    kind_of(&outcome.reply),
                    content_str(&outcome.reply, "status"),
                    stream_text.trim_end()
                )
            },
            "[\"iopub:status\", \"iopub:stream\", \"iopub:status\"]|shell:execute_reply|ok|echo says: hello dyn-rt",
            test_title = "client executes a directive cell: md-router-kernel proxies to the echo server kernel, its stream reaches the client"
        ),
        case!(
            || {
                let client = client_with_notebook("echo-by-name.ipynb", "demo.ipynb");
                let session = client.open_session("demo.ipynb", None).unwrap();
                let (cell_id, code) = code_cell_of("echo-by-name.ipynb");
                client
                    .execute(&session.kernel.id, &code, &cell_id, &session.id)
                    .unwrap();
                // the downstream kernel is a normal server kernel: visible in /api/kernels
                let kernels = client.list_kernels().unwrap();
                let mut names: Vec<String> = kernels.iter().map(|k| k.name.clone()).collect();
                names.sort();
                format!("{}|{}", session.kernel.name, names.join(","))
            },
            "dynrt|dynrt,echo",
            test_title =
                "after proxying, the downstream echo kernel appears in the server's kernel list"
        ),
        case!(
            || {
                // the same downstream kernel can be session-bound DIRECTLY
                let client = client_with_notebook("plain.ipynb", "direct.ipynb");
                let session = client
                    .open_session("direct.ipynb", Some("echo".to_string()))
                    .unwrap();
                let (cell_id, code) = code_cell_of("plain.ipynb");
                let outcome = client
                    .execute(&session.kernel.id, &code, &cell_id, &session.id)
                    .unwrap();
                let stream_text = outcome
                    .outputs
                    .iter()
                    .find(|m| m.envelope.header.msg_type == "stream")
                    .map(|m| content_str(m, "text"))
                    .unwrap_or_default();
                format!("{}|{}", session.kernel.name, stream_text.trim_end())
            },
            "echo|echo says: # just markdown\n\nno directives here",
            test_title = "litmus test: a session can bind the downstream kernel directly (same KernelBackend port, no md-router-kernel)"
        ),
        case!(
            || {
                let client = client_with_notebook("self-route.ipynb", "self.ipynb");
                let session = client.open_session("self.ipynb", None).unwrap();
                let (cell_id, code) = code_cell_of("self-route.ipynb");
                client
                    .execute(&session.kernel.id, &code, &cell_id, &session.id)
                    .err()
                    .map(|e| e.to_string())
                    .unwrap_or_else(|| "no error".to_string())
            },
            "server error: kernel error: md-router-kernel cannot route to its own spec: dynrt",
            test_title = "ipynb self-route through the composed server: recursion refused"
        ),
        case!(
            || {
                let client = client_with_notebook("echo-by-name.ipynb", "demo.ipynb");
                let session = client.open_session("demo.ipynb", None).unwrap();
                let info = client.kernel_info(&session.kernel.id).unwrap();
                format!(
                    "{}|{}|{}",
                    content_str(&info, "implementation"),
                    content_str(&info, "status"),
                    info.envelope.header.msg_type
                )
            },
            "dyn-rt-md-router-kernel-old|ok|kernel_info_reply",
            test_title =
                "kernel_info through the composed server reports the md-router-kernel proxy"
        ),
    ];
    let mut report = TestReport::new(
        "end_to_end_cases",
        "md-router-kernel adapters kernel: JupyterClient -> InProcessServer -> MdRouterKernel -> downstream server kernel (src/adapters/kernel.rs)",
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
