//! Data-driven suite for src/adapters/kernel.rs (ADR 0004/0009): the
//! ReferenceRouterProvisioner, plus a full end-to-end flow — JupyterClient ->
//! InProcessServer -> md-router-kernel proxy -> reference-router kernel ->
//! (op=run) rust-fn kernel — a direct session bound to reference-router (the
//! litmus test: same KernelBackend port), and late registration of a new
//! reference through the provisioner's shared registry after compose.

use std::sync::Arc;

use dyn_rt_jsonpath_reference_provider::adapters::jsonpath_provider::JsonPathReferenceIndex;
use dyn_rt_jupyter_client::adapters::client::inprocess::InProcessTransport;
use dyn_rt_jupyter_client::application::client::JupyterClient;
use dyn_rt_jupyter_protocol::adapters::nbformat::serde_json::SerdeJsonNotebookCodec;
use dyn_rt_jupyter_protocol::domain::NotebookCodec;
use dyn_rt_jupyter_server::domain::server::{Content, ContentModel, KernelProvisioner};
use dyn_rt_md_router_kernel_old::adapters::kernel::{
    MdRouterKernelProvisioner, compose_in_process_server,
};
use dyn_rt_reference_router_kernel::adapters::kernel::{
    REFERENCE_ROUTER_SPEC_NAME, ReferenceRouterProvisioner, register_on,
};
use dyn_rt_reference_router_kernel::domain::kernel::Reference;
use dyn_rt_reflect::{EntityMap, Reflect, box_reflect};
use dyn_rt_rust_fn_kernel_old::adapters::kernel::register_on as register_fn_on;
use dyn_rt_test_support::{TestReport, new_test_title};

use crate::common::{
    INVOKE_SHOUT_CODE, code_cell_of, content_str, fixture, fn_registry, kind_of, sample_registry,
};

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

/// The composed server: md-router-kernel (dynrt) + rust-fn + reference-router
/// sharing one ReferenceRegistry; demo.ipynb and lib.ipynb saved in contents.
/// Returns the client, the provisioner, and the jsonpath index handle (so
/// tests can register new references after compose).
fn composed_client() -> (
    JupyterClient<InProcessTransport>,
    ReferenceRouterProvisioner,
    Arc<JsonPathReferenceIndex>,
) {
    let md_provisioner = MdRouterKernelProvisioner::new();
    register_fn_on(&md_provisioner, fn_registry());
    let (rr_registry, index) = sample_registry();
    let rr_provisioner = ReferenceRouterProvisioner::new(rr_registry, Some("jsonpath".to_string()));
    register_on(&md_provisioner, rr_provisioner.clone());
    let server = compose_in_process_server(md_provisioner);
    rr_provisioner.set_server(&server);
    let client = JupyterClient::new(InProcessTransport::new(server), "client-session", "tester");
    let codec = SerdeJsonNotebookCodec;
    for (fixture_name, path) in [
        ("lookup-resolve.ipynb", "demo.ipynb"),
        ("lib.ipynb", "lib.ipynb"),
    ] {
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
    }
    (client, rr_provisioner, index)
}

/// Executes a fixture's code cell through a fresh default (dynrt) session and
/// summarizes: `kinds|reply_kind|status|result_text|evalue`.
fn exec_fixture(client: &JupyterClient<InProcessTransport>, fixture_name: &str) -> String {
    let session = client.open_session("demo.ipynb", None).unwrap();
    let (cell_id, code) = code_cell_of(fixture_name);
    exec_code(client, &session.kernel.id, &session.id, &code, &cell_id)
}

/// Executes raw code through an existing session/kernel and summarizes the
/// same way.
fn exec_code(
    client: &JupyterClient<InProcessTransport>,
    kernel_id: &str,
    session_id: &str,
    code: &str,
    cell_id: &str,
) -> String {
    let outcome = client
        .execute(kernel_id, code, cell_id, session_id)
        .unwrap();
    let kinds: Vec<String> = outcome.outputs.iter().map(kind_of).collect();
    let text = outcome
        .outputs
        .iter()
        .find(|m| m.envelope.header.msg_type == "execute_result")
        .map(result_text_of)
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
}

/// Reads the execute_result data text/plain from one broadcast message.
fn result_text_of(m: &dyn_rt_jupyter_protocol::domain::Message) -> String {
    let content = m
        .envelope
        .content
        .reflect_as_any()
        .downcast_ref::<EntityMap>()
        .unwrap();
    let data = dyn_rt_reflect::as_map(content.get("data").unwrap()).unwrap();
    data.reflect_get(&box_reflect("text/plain".to_string()))
        .and_then(|v| v.reflect_scalar_string())
        .unwrap_or_default()
}

#[test]
fn provisioner_cases() {
    let test_data: Vec<Case> = vec![
        case!(
            || {
                let specs = ReferenceRouterProvisioner::new(
                    sample_registry().0,
                    Some("jsonpath".to_string()),
                )
                .list_specs()
                .unwrap();
                let spec = &specs[0];
                let tags = dyn_rt_reflect::as_sequence(spec.metadata.get("tags").unwrap())
                    .unwrap()
                    .reflect_iter()
                    .filter_map(|v| v.reflect_scalar_string())
                    .collect::<Vec<_>>()
                    .join(",");
                let caps = dyn_rt_reflect::as_sequence(spec.metadata.get("capabilities").unwrap())
                    .unwrap()
                    .reflect_iter()
                    .filter_map(|v| v.reflect_scalar_string())
                    .collect::<Vec<_>>()
                    .join(",");
                format!("{}|{}|{}|{}", spec.name, spec.language, tags, caps)
            },
            "reference-router|markdown|lookup,path|resolve,run",
            test_title =
                "list_specs exposes the reference-router spec with tags/capabilities metadata"
        ),
        case!(
            || {
                let provisioner = ReferenceRouterProvisioner::new(sample_registry().0, None);
                provisioner
                    .launch("python3", None)
                    .err()
                    .map(|e| e.to_string())
                    .unwrap_or_else(|| "no error".to_string())
            },
            "unknown kernel: python3",
            test_title = "launch rejects a non-reference-router name"
        ),
        case!(
            || {
                let provisioner = ReferenceRouterProvisioner::new(sample_registry().0, None);
                provisioner
                    .launch(REFERENCE_ROUTER_SPEC_NAME, None)
                    .err()
                    .map(|e| e.to_string())
                    .unwrap_or_else(|| "no error".to_string())
            },
            "server adapter failed: reference-router provisioner has no server wired (call set_server after compose)",
            test_title = "launch before set_server fails with a clear adapter error"
        ),
        case!(
            || {
                let (registry, _index) = sample_registry();
                let provisioner =
                    ReferenceRouterProvisioner::new(registry.clone(), Some("jsonpath".to_string()));
                format!(
                    "{:?}|same={}",
                    provisioner.registry().db_types(),
                    Arc::ptr_eq(&provisioner.registry(), &registry)
                )
            },
            "[\"jsonpath\"]|same=true",
            test_title = "the provisioner shares its Arc<ReferenceRegistry> — providers register on it after the fact"
        ),
    ];
    let mut report = TestReport::new(
        "provisioner_cases",
        "reference-router-kernel adapters kernel: ReferenceRouterProvisioner (src/adapters/kernel.rs)",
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
                let (client, _prov, _index) = composed_client();
                let session = client.open_session("demo.ipynb", None).unwrap();
                let (cell_id, code) = code_cell_of("lookup-resolve.ipynb");
                let outcome = client
                    .execute(&session.kernel.id, &code, &cell_id, &session.id)
                    .unwrap();
                let text = outcome
                    .outputs
                    .iter()
                    .find(|m| m.envelope.header.msg_type == "execute_result")
                    .map(result_text_of)
                    .unwrap_or_default();
                format!(
                    "{}|kernel_ref={}",
                    content_str(&outcome.reply, "status"),
                    text.contains("kernel:rust-fn")
                )
            },
            "ok|kernel_ref=true",
            test_title = "client executes lookup-resolve.ipynb: dynrt proxy routes to reference-router, op=resolve returns the reference"
        ),
        case!(
            || {
                let (client, _prov, _index) = composed_client();
                exec_fixture(&client, "lookup-run.ipynb")
            },
            "[\"iopub:status\", \"iopub:execute_result\", \"iopub:status\"]|shell:execute_reply|ok|5|",
            test_title = "op=run: reference-router re-routes the referenced code to rust-fn through the server, add(2,3)=5"
        ),
        case!(
            || {
                let (client, _prov, _index) = composed_client();
                exec_fixture(&client, "lookup-default-db.ipynb")
            },
            "[\"iopub:status\", \"iopub:execute_result\", \"iopub:status\"]|shell:execute_reply|ok|hello ada|",
            test_title = "op=run with the kernel's default db: greet(ada) via $.refs.greet"
        ),
        case!(
            || {
                let (client, _prov, _index) = composed_client();
                exec_fixture(&client, "lookup-run-cell.ipynb")
            },
            "[\"iopub:status\", \"iopub:execute_result\", \"iopub:status\"]|shell:execute_reply|ok|5|",
            test_title = "op=run form B: reference points at lib.ipynb cell-invoke-add, read via contents service, then run on rust-fn"
        ),
        case!(
            || {
                let (client, _prov, _index) = composed_client();
                let got = exec_fixture(&client, "unknown-key.ipynb");
                format!(
                    "{}|matches={}",
                    got,
                    got.contains("no reference matches key")
                )
            },
            "[\"iopub:status\", \"iopub:error\", \"iopub:status\"]|shell:execute_reply|error||no reference matches key 'db_type 'jsonpath' in the cell'|matches=true",
            test_title =
                "unknown lookup key through the composed server: error broadcast + error reply"
        ),
        case!(
            || {
                let (client, _prov, _index) = composed_client();
                let got = exec_fixture(&client, "unknown-db.ipynb");
                format!(
                    "{}|sparql={}",
                    got,
                    got.contains("unknown reference_db_type 'sparql'")
                )
            },
            "[\"iopub:status\", \"iopub:error\", \"iopub:status\"]|shell:execute_reply|error||unknown reference_db_type 'sparql' (registered: [\"jsonpath\"])|sparql=true",
            test_title = "unknown reference_db_type through the composed server"
        ),
        case!(
            || {
                // litmus test: bind reference-router DIRECTLY as a session kernel
                let (client, _prov, _index) = composed_client();
                let session = client
                    .open_session("demo.ipynb", Some(REFERENCE_ROUTER_SPEC_NAME.to_string()))
                    .unwrap();
                let (cell_id, code) = code_cell_of("lookup-run.ipynb");
                let outcome = client
                    .execute(&session.kernel.id, &code, &cell_id, &session.id)
                    .unwrap();
                let text = outcome
                    .outputs
                    .iter()
                    .find(|m| m.envelope.header.msg_type == "execute_result")
                    .map(result_text_of)
                    .unwrap_or_default();
                format!(
                    "{}|{}|{}",
                    session.kernel.name,
                    content_str(&outcome.reply, "status"),
                    text
                )
            },
            "reference-router|ok|5",
            test_title = "a session can bind reference-router directly — same KernelBackend port, no router involved"
        ),
        case!(
            || {
                let (client, _prov, _index) = composed_client();
                // start the pipeline first (kernels appear once started)
                let _ = exec_fixture(&client, "lookup-run.ipynb");
                let mut names: Vec<String> = client
                    .list_kernels()
                    .unwrap()
                    .iter()
                    .map(|k| k.name.clone())
                    .collect();
                names.sort();
                format!("{:?}", names)
            },
            "[\"dynrt\", \"reference-router\", \"rust-fn\"]",
            test_title =
                "list_kernels shows dynrt + reference-router + rust-fn as ordinary server kernels"
        ),
        case!(
            || {
                // late registration: add $.refs.shout AFTER the composed server
                // exists, through the shared registry/index handle, then run it
                let (client, _prov, index) = composed_client();
                index
                    .register(
                        "$.refs.shout",
                        Reference {
                            kernel: Some("rust-fn".to_string()),
                            code: Some(INVOKE_SHOUT_CODE.to_string()),
                            ..Default::default()
                        },
                    )
                    .unwrap();
                let code = "```toml dynrt.md-router-kernel.config\nname = \"reference-router\"\n```\n\n```toml dynrt.reference-router-kernel.lookup\nreference_db_type = \"jsonpath\"\nop = \"run\"\n```\n\n```toml dynrt.jsonpath-reference-provider.lookup\nkey = \"$.refs.shout\"\n```\n";
                let session = client.open_session("demo.ipynb", None).unwrap();
                exec_code(&client, &session.kernel.id, &session.id, code, "cell-late")
            },
            "[\"iopub:status\", \"iopub:execute_result\", \"iopub:status\"]|shell:execute_reply|ok|HI!|",
            test_title =
                "a new reference registered after compose is immediately routable (shout(hi)=HI!)"
        ),
    ];
    let mut report = TestReport::new(
        "end_to_end_cases",
        "reference-router-kernel adapters kernel: JupyterClient -> InProcessServer -> MdRouterKernel -> ReferenceRouterKernel -> RustFnKernel (src/adapters/kernel.rs)",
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
