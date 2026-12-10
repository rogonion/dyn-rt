//! Data-driven suite for src/adapters/kernel.rs (ADR 0004/0009):
//! RustFnProvisioner spec/launch + register_on + a full end-to-end flow:
//! DefaultJupyterClient -> DefaultJupyterServer -> md-uri-router-kernel (proxy) ->
//! rust-fn-kernel (leaf) executing an invoke directive.

use std::sync::Arc;

use dyn_rt_jupyter_client::adapters::client::inprocess::InProcessTransport;
use dyn_rt_jupyter_client::application::client::DefaultJupyterClient;
use dyn_rt_jupyter_protocol::domain::msg;
use dyn_rt_jupyter_server::domain::server::{Content, ContentModel, KernelProvisioner};
use dyn_rt_md_uri_router_kernel::adapters::kernel::{
    MdUriRouterKernelProvisioner, compose_in_process_server,
};
use dyn_rt_rust_fn_kernel::adapters::kernel::{
    RUST_FN_SPEC_NAME, RUST_FN_URI_PATTERN, RustFnProvisioner, register_on,
};
use dyn_rt_rust_fn_kernel::application::kernel::{FnContext, FnRegistry};
use dyn_rt_test_support::{TestReport, new_test_title};

use crate::common::{
    cell, error_text, invoke_cell_add, registry_with_basics, reply_status, result_text,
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

#[test]
fn adapter_cases() {
    let test_data: Vec<Case> = vec![
        case!(
            || {
                let provisioner =
                    RustFnProvisioner::new(Arc::new(FnRegistry::new()), FnContext::new());
                let spec = RustFnProvisioner::spec();
                let specs = provisioner.list_specs().unwrap();
                format!(
                    "{}|{}|{}|{}",
                    spec.name,
                    specs.len(),
                    !spec.metadata.contains_key("uri_patterns"),
                    RUST_FN_URI_PATTERN
                )
            },
            "rust-fn|1|false|dynrt://rust-fn-kernel/**",
            test_title = "spec(): name rust-fn + uri_patterns metadata (seeds the router registry)"
        ),
        case!(
            || {
                let provisioner =
                    RustFnProvisioner::new(Arc::new(FnRegistry::new()), FnContext::new());
                let backend = provisioner.launch(RUST_FN_SPEC_NAME, None).unwrap();
                let info = backend.info();
                let unknown = provisioner.launch("other", None);
                format!("{}|{}", info.implementation, unknown.is_err())
            },
            "rust-fn-kernel|true",
            test_title = "launch rust-fn ok; unknown spec -> UnknownKernel"
        ),
        case!(
            || {
                // END-TO-END: client -> server -> md-uri-router (dynrt) -> rust-fn leaf
                let router_provisioner = MdUriRouterKernelProvisioner::new();
                let registry = Arc::new(registry_with_basics());
                let ctx = FnContext::new();
                register_on(&router_provisioner, registry.clone(), ctx.clone());
                let server = compose_in_process_server(router_provisioner);
                let client = DefaultJupyterClient::new(
                    InProcessTransport::new(server),
                    "client-session",
                    "tester",
                );
                client
                    .save_contents(
                        "demo.ipynb",
                        ContentModel {
                            path: String::new(),
                            content: Content::Notebook(dyn_rt_jupyter_server::empty_notebook()),
                            created: String::new(),
                            last_modified: String::new(),
                        },
                    )
                    .unwrap();
                // empty notebook -> default kernel name "dynrt" (the router)
                let session = client.open_session("demo.ipynb", None).unwrap();
                let outcome = client
                    .execute(
                        &session.kernel.id,
                        &invoke_cell_add(),
                        "cell-1",
                        &session.id,
                    )
                    .unwrap();
                let status = reply_status(&outcome.reply).unwrap();
                let results: Vec<String> = outcome
                    .outputs
                    .iter()
                    .filter(|m| m.envelope.header.msg_type == msg::EXECUTE_RESULT)
                    .filter_map(result_text)
                    .collect();
                format!("{}|{}|{}", session.kernel.name, status, results.join(","))
            },
            "dynrt|ok|42",
            test_title =
                "e2e: cell invoke directive routed by md-uri-router to the rust-fn leaf -> 42"
        ),
        case!(
            || {
                // e2e with ctx: set answer=42 via directive, then invoke read_ctx.
                // (two executions: one per cell)
                let router_provisioner = MdUriRouterKernelProvisioner::new();
                let registry = Arc::new(crate::common::registry_with_ctx_reader());
                let ctx = FnContext::new();
                register_on(&router_provisioner, registry.clone(), ctx.clone());
                let server = compose_in_process_server(router_provisioner);
                let client = DefaultJupyterClient::new(
                    InProcessTransport::new(server),
                    "client-session",
                    "tester",
                );
                client
                    .save_contents(
                        "demo.ipynb",
                        ContentModel {
                            path: String::new(),
                            content: Content::Notebook(dyn_rt_jupyter_server::empty_notebook()),
                            created: String::new(),
                            last_modified: String::new(),
                        },
                    )
                    .unwrap();
                let session = client.open_session("demo.ipynb", None).unwrap();
                let set_cell = cell(
                    "dynrt://rust-fn-kernel/ctx/set",
                    "key = \"answer\"\nvalue = 42\n",
                );
                let out1 = client
                    .execute(&session.kernel.id, &set_cell, "c1", &session.id)
                    .unwrap();
                let invoke_cell = cell("dynrt://rust-fn-kernel/invoke", "fn_name = \"read_ctx\"\n");
                let out2 = client
                    .execute(&session.kernel.id, &invoke_cell, "c2", &session.id)
                    .unwrap();
                let r2: Vec<String> = out2
                    .outputs
                    .iter()
                    .filter(|m| m.envelope.header.msg_type == msg::EXECUTE_RESULT)
                    .filter_map(result_text)
                    .collect();
                let s1 = reply_status(&out1.reply).unwrap();
                format!(
                    "{}|{}|{}",
                    s1,
                    reply_status(&out2.reply).unwrap(),
                    r2.join(",")
                )
            },
            "ok|ok|42",
            test_title =
                "e2e: ctx/set in one cell, invoke read_ctx in the next shares session ctx -> 42"
        ),
        case!(
            || {
                // e2e error path: unknown fn routed to rust-fn -> in-band error
                let router_provisioner = MdUriRouterKernelProvisioner::new();
                register_on(
                    &router_provisioner,
                    Arc::new(FnRegistry::new()),
                    FnContext::new(),
                );
                let server = compose_in_process_server(router_provisioner);
                let client = DefaultJupyterClient::new(
                    InProcessTransport::new(server),
                    "client-session",
                    "tester",
                );
                client
                    .save_contents(
                        "demo.ipynb",
                        ContentModel {
                            path: String::new(),
                            content: Content::Notebook(dyn_rt_jupyter_server::empty_notebook()),
                            created: String::new(),
                            last_modified: String::new(),
                        },
                    )
                    .unwrap();
                let session = client.open_session("demo.ipynb", None).unwrap();
                let bad = cell("dynrt://rust-fn-kernel/invoke", "fn_name = \"nope\"\n");
                let outcome = client
                    .execute(&session.kernel.id, &bad, "c1", &session.id)
                    .unwrap();
                let errs: Vec<String> = outcome
                    .outputs
                    .iter()
                    .filter(|m| m.envelope.header.msg_type == msg::ERROR)
                    .filter_map(error_text)
                    .collect();
                format!(
                    "{}|{}",
                    reply_status(&outcome.reply).unwrap(),
                    errs.join(",")
                )
            },
            "error|unknown fn: nope",
            test_title = "e2e: unknown fn -> UnknownFn error broadcast + error execute_reply through the router (resolution errors are not FnFailed-wrapped)"
        ),
    ];
    let mut report = TestReport::new(
        "rust_fn_adapter_cases",
        "rust-fn-kernel adapters: provisioner + register_on + e2e through md-uri-router-kernel (src/adapters/kernel.rs)",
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
