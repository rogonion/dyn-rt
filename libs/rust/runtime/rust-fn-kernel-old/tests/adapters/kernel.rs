//! Data-driven suite for src/adapters/kernel.rs (ADR 0004/0009): the
//! RustFnProvisioner, plus a full end-to-end flow — JupyterClient ->
//! InProcessServer -> md-router-kernel proxy -> rust-fn kernel — and a direct
//! session bound to rust-fn (the litmus test: same KernelBackend port).

use dyn_rt_jupyter_client::adapters::client::inprocess::InProcessTransport;
use dyn_rt_jupyter_client::application::client::JupyterClient;
use dyn_rt_jupyter_protocol::adapters::nbformat::serde_json::SerdeJsonNotebookCodec;
use dyn_rt_jupyter_protocol::domain::NotebookCodec;
use dyn_rt_jupyter_server::domain::server::{Content, ContentModel, KernelProvisioner};
use dyn_rt_md_router_kernel_old::adapters::kernel::{
    MdRouterKernelProvisioner, compose_in_process_server,
};
use dyn_rt_reflect::EntityMap;
use dyn_rt_rust_fn_kernel_old::adapters::kernel::{RustFnProvisioner, register_on};
use dyn_rt_test_support::{TestReport, new_test_title};

use crate::common::{code_cell_of, content_str, fixture, kind_of, sample_registry};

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

/// The composed server: md-router-kernel (dynrt) + rust-fn sharing one registry.
fn composed_client(fixture_name: &str, path: &str) -> JupyterClient<InProcessTransport> {
    let registry = sample_registry();
    let provisioner = MdRouterKernelProvisioner::new();
    register_on(&provisioner, registry);
    let server = compose_in_process_server(provisioner);
    let client = JupyterClient::new(InProcessTransport::new(server), "client-session", "tester");
    let codec = SerdeJsonNotebookCodec;
    let nb = codec.from_json(&fixture(fixture_name)).unwrap();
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
                let specs = RustFnProvisioner::new(sample_registry())
                    .list_specs()
                    .unwrap();
                let spec = &specs[0];
                format!(
                    "{}|{}|{}|{:?}",
                    spec.name,
                    spec.language,
                    spec.metadata.get("tags").map(|_| "tags").unwrap_or("?"),
                    spec.metadata.get("capabilities").is_some()
                )
            },
            "rust-fn|rust|tags|true",
            test_title = "list_specs exposes the rust-fn spec with tags/capabilities metadata"
        ),
        case!(
            || {
                let provisioner = RustFnProvisioner::new(sample_registry());
                provisioner
                    .launch("python3", None)
                    .err()
                    .map(|e| e.to_string())
                    .unwrap_or_else(|| "no error".to_string())
            },
            "unknown kernel: python3",
            test_title = "launch rejects a non-rust-fn name"
        ),
        case!(
            || {
                let provisioner = RustFnProvisioner::new(sample_registry());
                let backend = provisioner.launch("rust-fn", None).unwrap();
                backend.info().implementation
            },
            "rust-fn-kernel",
            test_title = "launch returns a rust-fn kernel sharing the provisioner's registry"
        ),
    ];
    let mut report = TestReport::new(
        "provisioner_cases",
        "rust-fn-kernel adapters kernel: RustFnProvisioner (src/adapters/kernel.rs)",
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
                let client = composed_client("invoke-add.ipynb", "demo.ipynb");
                let session = client.open_session("demo.ipynb", None).unwrap();
                let (cell_id, code) = code_cell_of("invoke-add.ipynb");
                let outcome = client
                    .execute(&session.kernel.id, &code, &cell_id, &session.id)
                    .unwrap();
                let kinds: Vec<String> = outcome.outputs.iter().map(kind_of).collect();
                let text = outcome
                    .outputs
                    .iter()
                    .find(|m| m.envelope.header.msg_type == "execute_result")
                    .map(|m| {
                        let content = m
                            .envelope
                            .content
                            .reflect_as_any()
                            .downcast_ref::<EntityMap>()
                            .unwrap();
                        let data = dyn_rt_reflect::as_map(content.get("data").unwrap()).unwrap();
                        data.reflect_get(&dyn_rt_reflect::box_reflect("text/plain".to_string()))
                            .and_then(|v| v.reflect_scalar_string())
                            .unwrap_or_else(|| "?".to_string())
                    })
                    .unwrap_or_default();
                let evalue = outcome
                    .outputs
                    .iter()
                    .find(|m| m.envelope.header.msg_type == "error")
                    .map(|m| content_str(m, "evalue"))
                    .unwrap_or_default();
                format!(
                    "{:?}|{}|{}|{}|{}",
                    kinds,
                    kind_of(&outcome.reply),
                    content_str(&outcome.reply, "status"),
                    text,
                    evalue
                )
            },
            "[\"iopub:status\", \"iopub:execute_result\", \"iopub:status\"]|shell:execute_reply|ok|5|",
            test_title =
                "client executes invoke-add.ipynb: md-router-kernel routes to rust-fn, add(2,3)=5"
        ),
        case!(
            || {
                let client = composed_client("invoke-nested.ipynb", "demo.ipynb");
                let session = client.open_session("demo.ipynb", None).unwrap();
                let (cell_id, code) = code_cell_of("invoke-nested.ipynb");
                let outcome = client
                    .execute(&session.kernel.id, &code, &cell_id, &session.id)
                    .unwrap();
                let text = outcome
                    .outputs
                    .iter()
                    .find(|m| m.envelope.header.msg_type == "execute_result")
                    .map(|m| {
                        let content = m
                            .envelope
                            .content
                            .reflect_as_any()
                            .downcast_ref::<EntityMap>()
                            .unwrap();
                        let data = dyn_rt_reflect::as_map(content.get("data").unwrap()).unwrap();
                        data.reflect_get(&dyn_rt_reflect::box_reflect("text/plain".to_string()))
                            .and_then(|v| v.reflect_scalar_string())
                            .unwrap_or_else(|| "?".to_string())
                    })
                    .unwrap_or_default();
                let mut names: Vec<String> = client
                    .list_kernels()
                    .unwrap()
                    .iter()
                    .map(|k| k.name.clone())
                    .collect();
                names.sort();
                format!("{}|{:?}", text, names)
            },
            "HELLO ADA!|[\"dynrt\", \"rust-fn\"]",
            test_title =
                "nested invocation through the proxy; rust-fn appears as a normal server kernel"
        ),
        case!(
            || {
                // litmus test: bind rust-fn DIRECTLY as a session kernel
                let client = composed_client("invoke-add.ipynb", "direct.ipynb");
                let session = client
                    .open_session("direct.ipynb", Some("rust-fn".to_string()))
                    .unwrap();
                let (cell_id, code) = code_cell_of("invoke-add.ipynb");
                let outcome = client
                    .execute(&session.kernel.id, &code, &cell_id, &session.id)
                    .unwrap();
                format!(
                    "{}|{}",
                    session.kernel.name,
                    content_str(&outcome.reply, "status")
                )
            },
            "rust-fn|ok",
            test_title =
                "a session can bind rust-fn directly — same KernelBackend port, no router involved"
        ),
        case!(
            || {
                let client = composed_client("unknown-fn.ipynb", "err.ipynb");
                let session = client.open_session("err.ipynb", None).unwrap();
                let (cell_id, code) = code_cell_of("unknown-fn.ipynb");
                let outcome = client
                    .execute(&session.kernel.id, &code, &cell_id, &session.id)
                    .unwrap();
                let evalue = outcome
                    .outputs
                    .iter()
                    .find(|m| m.envelope.header.msg_type == "error")
                    .map(|m| content_str(m, "evalue"))
                    .unwrap_or_default();
                format!("{}|{}", content_str(&outcome.reply, "status"), evalue)
            },
            "error|unknown fn: nope",
            test_title = "unknown fn through the composed server: error broadcast + error reply"
        ),
    ];
    let mut report = TestReport::new(
        "end_to_end_cases",
        "rust-fn-kernel adapters kernel: JupyterClient -> InProcessServer -> MdRouterKernel -> RustFnKernel (src/adapters/kernel.rs)",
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
