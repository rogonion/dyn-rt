//! Data-driven suite for src/application/kernel/reference_router_kernel.rs
//! (ADR 0004/0009): the ReferenceRouterKernel KernelBackend on `.ipynb`
//! fixtures from `libs/testdata/reference-router-kernel/` — resolve vs run,
//! default db, form-B references through the contents service, execution-flag
//! pass-through, error outcomes, silent mode, shutdown/interrupt.

// Reflect values are not Send/Sync, so the router Arc is not either — fine for tests.
#![allow(clippy::arc_with_non_send_sync)]

use std::sync::Arc;

use dyn_rt_jupyter_protocol::adapters::nbformat::serde_json::SerdeJsonNotebookCodec;
use dyn_rt_jupyter_protocol::domain::NotebookCodec;
use dyn_rt_jupyter_protocol::domain::msg;
use dyn_rt_jupyter_server::application::server::InMemoryContentsService;
use dyn_rt_jupyter_server::domain::server::{
    Content, ContentModel, ContentsService, ExecutionContext, KernelBackend, KernelReply,
};
use dyn_rt_reference_router_kernel::application::kernel::ReferenceRouterKernel;
use dyn_rt_reflect::{EntityMap, Reflect, box_reflect};
use dyn_rt_test_support::{TestReport, new_test_title};

use crate::common::{
    StubRouter, code_cell_of, content_i64, content_str, execute_request_flags,
    execute_request_full, fixture, fn_registry, kind_of, request_of, sample_registry,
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

/// Builds a kernel over the sample registry and the given router.
fn kernel(
    router: Arc<StubRouter>,
    contents: Option<Arc<dyn ContentsService>>,
    default_db: Option<&str>,
) -> ReferenceRouterKernel {
    let (registry, _index) = sample_registry();
    ReferenceRouterKernel::new(
        registry,
        router,
        contents,
        default_db.map(|s| s.to_string()),
    )
}

/// A contents service with `lib.ipynb` (the form-B target) saved.
fn contents_with_lib() -> Arc<dyn ContentsService> {
    let contents = InMemoryContentsService::new();
    let codec = SerdeJsonNotebookCodec;
    let nb = codec.from_json(&fixture("lib.ipynb")).expect("valid ipynb");
    contents
        .save(
            "lib.ipynb",
            ContentModel {
                path: "lib.ipynb".to_string(),
                content: Content::Notebook(nb),
                created: String::new(),
                last_modified: String::new(),
            },
        )
        .expect("save");
    Arc::new(contents)
}

fn run_fixture_cell(
    kernel: &mut ReferenceRouterKernel,
    fixture_name: &str,
    silent: bool,
) -> KernelReply {
    let (cell_id, code) = code_cell_of(fixture_name);
    let request = execute_request_flags(&code, &cell_id, silent);
    kernel
        .handle(&request, &ExecutionContext::default())
        .expect("handle")
}

/// Summarizes: `reply_kind|status|count|broadcast_kinds`.
fn summarize(reply: &KernelReply) -> String {
    let head = reply.reply.as_ref().expect("reply");
    let kinds: Vec<String> = reply.broadcasts.iter().map(kind_of).collect();
    format!(
        "{}|{}|{}|{}",
        kind_of(head),
        content_str(head, "status"),
        content_i64(head, "execution_count"),
        kinds.join(",")
    )
}

/// Reads the execute_result data text/plain from broadcasts.
fn result_text(reply: &KernelReply) -> String {
    let msg = reply
        .broadcasts
        .iter()
        .find(|m| m.envelope.header.msg_type == "execute_result")
        .expect("execute_result");
    let content = msg
        .envelope
        .content
        .reflect_as_any()
        .downcast_ref::<EntityMap>()
        .unwrap();
    let data = content.get("data").unwrap();
    let data_map = dyn_rt_reflect::as_map(data).unwrap();
    data_map
        .reflect_get(&box_reflect("text/plain".to_string()))
        .and_then(|v| v.reflect_scalar_string())
        .unwrap_or_else(|| "<missing>".to_string())
}

/// Reads the error broadcast evalue, if any.
fn error_value(reply: &KernelReply) -> String {
    reply
        .broadcasts
        .iter()
        .find(|m| m.envelope.header.msg_type == "error")
        .map(|m| content_str(m, "evalue"))
        .unwrap_or_default()
}

#[test]
fn kernel_cases() {
    let test_data: Vec<Case> = vec![
        case!(
            || {
                let router = Arc::new(StubRouter::new());
                let mut kernel = kernel(router.clone(), None, None);
                let outcome = run_fixture_cell(&mut kernel, "lookup-resolve.ipynb", false);
                let text = result_text(&outcome);
                format!(
                    "{}|kernel:rust-fn={}|routed={:?}",
                    summarize(&outcome),
                    text.contains("kernel:rust-fn"),
                    router.routed_names()
                )
            },
            "shell:execute_reply|ok|1|iopub:execute_result|kernel:rust-fn=true|routed=[]",
            test_title =
                "op=resolve (default) returns the reference as execute_result; nothing is routed"
        ),
        case!(
            || {
                let router = Arc::new(StubRouter::new());
                let mut kernel = kernel(router.clone(), None, None);
                let outcome = run_fixture_cell(&mut kernel, "lookup-resolve.ipynb", true);
                format!("{}|{}", summarize(&outcome), outcome.broadcasts.len())
            },
            "shell:execute_reply|ok|1||0",
            test_title = "silent=true suppresses the execute_result broadcast"
        ),
        case!(
            || {
                let router = Arc::new(StubRouter::rust_fn(fn_registry()));
                let mut kernel = kernel(router.clone(), None, None);
                let outcome = run_fixture_cell(&mut kernel, "lookup-run.ipynb", false);
                let routed = router.routed.lock().expect("routed").clone();
                format!(
                    "{}|{}|{:?}|invoke={}",
                    summarize(&outcome),
                    result_text(&outcome),
                    router.routed_names(),
                    routed[0].1.contains("rust-fn-kernel.invoke")
                )
            },
            "shell:execute_reply|ok|1|iopub:execute_result|5|[\"rust-fn\"]|invoke=true",
            test_title =
                "op=run re-routes the referenced inline code to kernel rust-fn (add(2,3)=5)"
        ),
        case!(
            || {
                let router = Arc::new(StubRouter::rust_fn(fn_registry()));
                let mut kernel = kernel(router.clone(), None, Some("jsonpath"));
                let outcome = run_fixture_cell(&mut kernel, "lookup-default-db.ipynb", false);
                format!(
                    "{}|{}|{:?}",
                    summarize(&outcome),
                    result_text(&outcome),
                    router.routed_names()
                )
            },
            "shell:execute_reply|ok|1|iopub:execute_result|hello ada|[\"rust-fn\"]",
            test_title = "op=run with no reference_db_type uses the kernel's default db (greet)"
        ),
        case!(
            || {
                let router = Arc::new(StubRouter::rust_fn(fn_registry()));
                let mut kernel = kernel(router.clone(), None, None);
                let outcome = run_fixture_cell(&mut kernel, "lookup-default-db.ipynb", false);
                format!("{}|{}", summarize(&outcome), error_value(&outcome))
            },
            "shell:execute_reply|error|1|iopub:error|no reference_db_type in lookup and no default db configured",
            test_title = "no reference_db_type and no default db: error reply + error broadcast"
        ),
        case!(
            || {
                let router = Arc::new(StubRouter::new());
                let mut kernel = kernel(router.clone(), None, None);
                let outcome = run_fixture_cell(&mut kernel, "unknown-key.ipynb", false);
                format!(
                    "{}|matches={}",
                    summarize(&outcome),
                    error_value(&outcome).contains("no reference matches key")
                )
            },
            "shell:execute_reply|error|1|iopub:error|matches=true",
            test_title = "unmatched lookup key: UnknownReference error broadcast"
        ),
        case!(
            || {
                let router = Arc::new(StubRouter::new());
                let mut kernel = kernel(router.clone(), None, None);
                let outcome = run_fixture_cell(&mut kernel, "unknown-db.ipynb", false);
                format!(
                    "{}|sparql={}",
                    summarize(&outcome),
                    error_value(&outcome).contains("unknown reference_db_type 'sparql'")
                )
            },
            "shell:execute_reply|error|1|iopub:error|sparql=true",
            test_title = "unregistered db type: UnknownDbType error broadcast"
        ),
        case!(
            || {
                let router = Arc::new(StubRouter::new());
                let mut kernel = kernel(router.clone(), None, None);
                let outcome = run_fixture_cell(&mut kernel, "missing-provider-tag.ipynb", false);
                format!(
                    "{}|tag={}",
                    summarize(&outcome),
                    error_value(&outcome)
                        .contains("no dynrt.jsonpath-reference-provider.lookup snippet in cell")
                )
            },
            "shell:execute_reply|error|1|iopub:error|tag=true",
            test_title = "provider's own tag missing from the raw code: the PROVIDER reports it (router stays agnostic)"
        ),
        case!(
            || {
                let router = Arc::new(StubRouter::rust_fn(fn_registry()));
                let mut kernel = kernel(router.clone(), Some(contents_with_lib()), None);
                let outcome = run_fixture_cell(&mut kernel, "lookup-run-cell.ipynb", false);
                let routed = router.routed.lock().expect("routed").clone();
                format!(
                    "{}|{}|cell_code={}",
                    summarize(&outcome),
                    result_text(&outcome),
                    routed[0].1.contains("fn_name = \"add\"")
                )
            },
            "shell:execute_reply|ok|1|iopub:execute_result|5|cell_code=true",
            test_title = "op=run form B: notebook+cell_id reference is read via the contents service, then routed"
        ),
        case!(
            || {
                let router = Arc::new(StubRouter::new());
                let mut kernel = kernel(router.clone(), None, None);
                let outcome = run_fixture_cell(&mut kernel, "lookup-run-cell.ipynb", false);
                format!(
                    "{}|wired={}",
                    summarize(&outcome),
                    error_value(&outcome).contains("no contents service wired")
                )
            },
            "shell:execute_reply|error|1|iopub:error|wired=true",
            test_title = "form-B reference without a wired contents service: ResolveFailed"
        ),
        case!(
            || {
                let router = Arc::new(StubRouter::rust_fn(fn_registry()));
                let mut kernel = kernel(router.clone(), None, None);
                let (cell_id, code) = code_cell_of("lookup-run.ipynb");
                let request = execute_request_full(&code, &cell_id, false, false, false, false);
                let outcome = kernel
                    .handle(&request, &ExecutionContext::default())
                    .expect("handle");
                let routed = router.routed.lock().expect("routed").clone();
                let r = &routed[0];
                format!(
                    "{}|flags={}|{}|{}|{}|{}",
                    summarize(&outcome),
                    r.0,
                    r.2,
                    r.3,
                    r.4,
                    r.5
                )
            },
            "shell:execute_reply|ok|1|iopub:execute_result|flags=rust-fn|false|false|false|false",
            test_title = "execution flags pass through untouched (silent/store_history/allow_stdin all false)"
        ),
        case!(
            || {
                let router = Arc::new(StubRouter::new());
                let mut kernel = kernel(router, None, None);
                let shutdown = request_of(
                    msg::SHUTDOWN_REQUEST,
                    dyn_rt_reflect::entity_map! { "restart" => true },
                );
                let outcome = kernel
                    .handle(&shutdown, &ExecutionContext::default())
                    .expect("handle");
                let interrupt = request_of(msg::INTERRUPT_REQUEST, EntityMap::new());
                kernel
                    .handle(&interrupt, &ExecutionContext::default())
                    .expect("handle");
                format!(
                    "{}|{:?}|{}",
                    kind_of(outcome.reply.as_ref().expect("reply")),
                    kernel.shutdowns(),
                    kernel.interrupted()
                )
            },
            "shell:shutdown_reply|[true]|true",
            test_title = "shutdown/interrupt requests are handled like any kernel backend"
        ),
    ];
    let mut report = TestReport::new(
        "kernel_cases",
        "reference-router-kernel application reference_router_kernel: ReferenceRouterKernel (src/application/kernel/reference_router_kernel.rs)",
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
