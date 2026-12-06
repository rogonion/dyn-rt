//! Data-driven suite for src/adapters/kernel.rs (ADR 0004/0009): the
//! SuperKernelProvisioner plus a full end-to-end flow — JupyterClient →
//! InProcessServer (super-kernel provisioner) → SuperKernel → directive
//! handler — proving a standard protocol client drives dyn-rt directives.

use dyn_rt_jupyter_client::adapters::client::inprocess::InProcessTransport;
use dyn_rt_jupyter_client::application::client::JupyterClient;
use dyn_rt_jupyter_protocol::adapters::nbformat::serde_json::SerdeJsonNotebookCodec;
use dyn_rt_jupyter_protocol::domain::NotebookCodec;
use dyn_rt_jupyter_server::adapters::server::inprocess::InProcessServer;
use dyn_rt_jupyter_server::domain::server::{Content, ContentModel, KernelProvisioner};
use dyn_rt_super_kernel::adapters::kernel::SuperKernelProvisioner;
use dyn_rt_test_support::{TestReport, new_test_title};

use crate::common::{EchoHandler, PlainHandler, content_i64, content_str, kind_of, testdata};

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

fn provisioner() -> SuperKernelProvisioner {
    let mut provisioner = SuperKernelProvisioner::new();
    provisioner.register_handler("echo", || Box::new(EchoHandler));
    provisioner.set_default_handler(|| Box::new(PlainHandler));
    provisioner
}

/// A client wired to an InProcessServer running the super-kernel, with the
/// shared kitchen-sink notebook saved as demo.ipynb and a session open.
fn client_with_session() -> (JupyterClient<InProcessTransport>, String, String) {
    let server = InProcessServer::new(Box::new(provisioner()));
    let transport = InProcessTransport::new(server);
    let client = JupyterClient::new(transport, "client-session", "tester");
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
        .unwrap();
    let session = client.open_session("demo.ipynb", None).unwrap();
    (client, session.kernel.id.clone(), session.id.clone())
}

#[test]
fn provisioner_cases() {
    let test_data: Vec<Case> = vec![
        case!(
            || {
                let specs = provisioner().list_specs().unwrap();
                let spec = &specs[0];
                format!(
                    "{}|{}|{}|{}",
                    specs.len(),
                    spec.name,
                    spec.language,
                    spec.metadata.get_str("directive_prefix").unwrap_or("?")
                )
            },
            "1|dynrt|markdown|dynrt:",
            test_title = "list_specs exposes the dynrt markdown kernel spec"
        ),
        case!(
            || {
                provisioner()
                    .launch("python3", None)
                    .err()
                    .map(|e| e.to_string())
                    .unwrap_or_else(|| "no error".to_string())
            },
            "unknown kernel: python3",
            test_title = "launch rejects a non-dynrt kernel name"
        ),
        case!(
            || {
                let backend = provisioner().launch("dynrt", None).unwrap();
                let info = backend.info();
                format!("{}|{}", info.implementation, info.language_info.name)
            },
            "dyn-rt-super-kernel|markdown",
            test_title = "launch returns a super-kernel backend"
        ),
    ];
    let mut report = TestReport::new(
        "provisioner_cases",
        "super-kernel adapters kernel: SuperKernelProvisioner (src/adapters/kernel.rs)",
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
                let (client, kernel_id, session_id) = client_with_session();
                let outcome = client
                    .execute(
                        &kernel_id,
                        "<!-- dynrt:kernel echo -->\n<!-- dynrt:echo hello dyn-rt -->\n",
                        "code-0001",
                        &session_id,
                    )
                    .unwrap();
                let kinds: Vec<String> = outcome.outputs.iter().map(kind_of).collect();
                let stream_text = outcome
                    .outputs
                    .iter()
                    .find(|m| m.envelope.header.msg_type == "stream")
                    .map(|m| content_str(m, "text"))
                    .unwrap_or_default();
                format!(
                    "{:?}|{}|{}|{}|{}",
                    kinds,
                    kind_of(&outcome.reply),
                    content_str(&outcome.reply, "status"),
                    content_i64(&outcome.reply, "execution_count"),
                    stream_text.trim_end()
                )
            },
            "[\"iopub:status\", \"iopub:stream\", \"iopub:execute_result\", \"iopub:status\"]|shell:execute_reply|ok|1|hello dyn-rt",
            test_title = "client executes a directive cell through the composed server: stream + execute_result + ok reply"
        ),
        case!(
            || {
                let (client, kernel_id, session_id) = client_with_session();
                let outcome = client
                    .execute(
                        &kernel_id,
                        "# plain markdown, no directives\n",
                        "code-0002",
                        &session_id,
                    )
                    .unwrap();
                let stream_text = outcome
                    .outputs
                    .iter()
                    .find(|m| m.envelope.header.msg_type == "stream")
                    .map(|m| content_str(m, "text"))
                    .unwrap_or_default();
                format!(
                    "{}|{}|{}",
                    kind_of(&outcome.reply),
                    content_str(&outcome.reply, "status"),
                    stream_text.trim_end()
                )
            },
            "shell:execute_reply|ok|plain: code-0002",
            test_title =
                "cell without dynrt:kernel goes to the default handler via the composed server"
        ),
        case!(
            || {
                let (client, kernel_id, session_id) = client_with_session();
                let first = client
                    .execute(
                        &kernel_id,
                        "<!-- dynrt:kernel echo -->\n",
                        "c1",
                        &session_id,
                    )
                    .unwrap();
                let second = client
                    .execute(
                        &kernel_id,
                        "<!-- dynrt:kernel echo -->\n",
                        "c2",
                        &session_id,
                    )
                    .unwrap();
                format!(
                    "{}|{}",
                    content_i64(&first.reply, "execution_count"),
                    content_i64(&second.reply, "execution_count")
                )
            },
            "1|2",
            test_title = "execution_count increments across client execute calls on one kernel"
        ),
        case!(
            || {
                let (client, kernel_id, _session_id) = client_with_session();
                let info = client.kernel_info(&kernel_id).unwrap();
                format!(
                    "{}|{}|{}",
                    content_str(&info, "implementation"),
                    content_str(&info, "status"),
                    info.envelope.header.msg_type
                )
            },
            "dyn-rt-super-kernel|ok|kernel_info_reply",
            test_title = "kernel_info through the composed server reports the super-kernel"
        ),
    ];
    let mut report = TestReport::new(
        "end_to_end_cases",
        "super-kernel adapters kernel: JupyterClient -> InProcessServer -> SuperKernel -> handler (src/adapters/kernel.rs)",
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
