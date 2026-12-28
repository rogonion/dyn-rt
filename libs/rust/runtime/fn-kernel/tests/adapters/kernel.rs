//! Data-driven suite for src/adapters/kernel/mod.rs (ADR 0004/0009):
//! FnKernelProvisioner spec/launch + register_on + a full end-to-end flow:
//! DefaultJupyterClient -> DefaultJupyterServer -> md-uri-router-kernel (proxy) ->
//! fn-kernel (leaf) executing an invoke directive.

use std::sync::Arc;

use dyn_rt_fn_kernel::adapters::kernel::{
    FN_SPEC_NAME, FN_URI_PATTERN, FnKernelProvisioner, register_on,
};
use dyn_rt_fn_kernel::adapters::registry::DefaultFnRegistry;
use dyn_rt_fn_kernel::domain::ctx::FnContext;
use dyn_rt_jupyter_client::DefaultJupyterClient;
use dyn_rt_jupyter_client::adapters::client::local::LocalTransport;
use dyn_rt_jupyter_protocol::domain::msg;
use dyn_rt_jupyter_server::domain::server::{Content, ContentModel, KernelProvisioner};
use dyn_rt_md_uri_router_kernel::adapters::kernel::{
    MdUriRouterKernelProvisioner, compose_local_server,
};
use dyn_rt_test_support::{TestReport, new_test_title};
use std::future::Future;
use std::pin::Pin;

use crate::common::{
    cell, error_text, invoke_cell_add, registry_with_basics, reply_status, result_text,
};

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
async fn adapter_cases() {
    let test_data: Vec<Case> = vec![
        case!(
            async {
                {
                    let provisioner = FnKernelProvisioner::new(
                        Arc::new(DefaultFnRegistry::new()),
                        FnContext::new(),
                    );
                    let spec = FnKernelProvisioner::spec();
                    let specs = provisioner.list_specs().unwrap();
                    format!(
                        "{}|{}|{}|{}",
                        spec.name,
                        specs.len(),
                        !spec.metadata.contains_key("uri_patterns"),
                        FN_URI_PATTERN
                    )
                }
            },
            "fn|1|false|dynrt://fn-kernel/**",
            test_title = "spec(): name fn + uri_patterns metadata (seeds the router registry)"
        ),
        case!(
            async {
                {
                    let provisioner = FnKernelProvisioner::new(
                        Arc::new(DefaultFnRegistry::new()),
                        FnContext::new(),
                    );
                    let backend = provisioner.launch(FN_SPEC_NAME, None).await.unwrap();
                    let info = backend.info();
                    let unknown = provisioner.launch("other", None).await;
                    format!("{}|{}", info.implementation, unknown.is_err())
                }
            },
            "fn-kernel|true",
            test_title = "launch fn ok; unknown spec -> UnknownKernel"
        ),
        case!(
            async {
                {
                    // END-TO-END: client -> server -> md-uri-router (dynrt) -> rust-fn leaf
                    let router_provisioner = MdUriRouterKernelProvisioner::new();
                    let registry = Arc::new(registry_with_basics());
                    let ctx = FnContext::new();
                    register_on(&router_provisioner, registry.clone(), ctx.clone());
                    let server = compose_local_server(router_provisioner);
                    let client = DefaultJupyterClient::new(
                        LocalTransport::new(server),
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
                        .await
                        .unwrap();
                    // empty notebook -> default kernel name "dynrt" (the router)
                    let session = client.open_session("demo.ipynb", None).await.unwrap();
                    let outcome = client
                        .execute(
                            &session.kernel.id,
                            &invoke_cell_add(),
                            "cell-1",
                            &session.id,
                        )
                        .await
                        .unwrap();
                    let status = reply_status(&outcome.reply).unwrap();
                    let results: Vec<String> = outcome
                        .outputs
                        .iter()
                        .filter(|m| m.envelope.header.msg_type == msg::EXECUTE_RESULT)
                        .filter_map(result_text)
                        .collect();
                    format!("{}|{}|{}", session.kernel.name, status, results.join(","))
                }
            },
            "dynrt|ok|42",
            test_title = "e2e: cell invoke directive routed by md-uri-router to the fn leaf -> 42"
        ),
        case!(
            async {
                {
                    // e2e with ctx: set answer=42 via directive, then invoke read_ctx.
                    // (two executions: one per cell)
                    let router_provisioner = MdUriRouterKernelProvisioner::new();
                    let registry = Arc::new(crate::common::registry_with_ctx_reader());
                    let ctx = FnContext::new();
                    register_on(&router_provisioner, registry.clone(), ctx.clone());
                    let server = compose_local_server(router_provisioner);
                    let client = DefaultJupyterClient::new(
                        LocalTransport::new(server),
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
                        .await
                        .unwrap();
                    let session = client.open_session("demo.ipynb", None).await.unwrap();
                    let set_cell = cell(
                        "dynrt://fn-kernel/ctx/set",
                        "key = \"answer\"\nvalue = 42\n",
                    );
                    let out1 = client
                        .execute(&session.kernel.id, &set_cell, "c1", &session.id)
                        .await
                        .unwrap();
                    let invoke_cell = cell("dynrt://fn-kernel/invoke", "fn_name = \"read_ctx\"\n");
                    let out2 = client
                        .execute(&session.kernel.id, &invoke_cell, "c2", &session.id)
                        .await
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
                }
            },
            "ok|ok|42",
            test_title =
                "e2e: ctx/set in one cell, invoke read_ctx in the next shares session ctx -> 42"
        ),
        case!(
            async {
                {
                    // e2e error path: unknown fn routed to rust-fn -> in-band error
                    let router_provisioner = MdUriRouterKernelProvisioner::new();
                    register_on(
                        &router_provisioner,
                        Arc::new(DefaultFnRegistry::new()),
                        FnContext::new(),
                    );
                    let server = compose_local_server(router_provisioner);
                    let client = DefaultJupyterClient::new(
                        LocalTransport::new(server),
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
                        .await
                        .unwrap();
                    let session = client.open_session("demo.ipynb", None).await.unwrap();
                    let bad = cell("dynrt://fn-kernel/invoke", "fn_name = \"nope\"\n");
                    let outcome = client
                        .execute(&session.kernel.id, &bad, "c1", &session.id)
                        .await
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
                }
            },
            "error|unknown fn: nope",
            test_title = "e2e: unknown fn -> UnknownFn error broadcast + error execute_reply through the router (resolution errors are not FnFailed-wrapped)"
        ),
    ];
    let mut report = TestReport::new(
        "rust_fn_adapter_cases",
        "fn-kernel adapters: provisioner + register_on + e2e through md-uri-router-kernel (src/adapters/kernel/mod.rs)",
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
