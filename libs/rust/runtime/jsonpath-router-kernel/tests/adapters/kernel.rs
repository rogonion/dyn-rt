//! Data-driven suite for src/adapters/kernel.rs (ADR 0004/0009):
//! JsonPathRouterProvisioner spec/launch + register_on + wire_router, and a
//! full end-to-end flow: JupyterClient -> InProcessServer -> md-uri-router
//! (dynrt) -> jsonpath-router-kernel (middleware) -> back to dynrt ->
//! rust-fn-kernel (leaf) executing the resolved invoke directive.

use std::sync::Arc;

use dyn_rt_jsonpath_router_kernel::adapters::kernel::{
    JSONPATH_ROUTER_SPEC_NAME, JSONPATH_ROUTER_URI_PATTERN, JsonPathRouterProvisioner, register_on,
    wire_router,
};
use dyn_rt_jupyter_client::adapters::client::inprocess::InProcessTransport;
use dyn_rt_jupyter_client::application::client::JupyterClient;
use dyn_rt_jupyter_protocol::domain::msg;
use dyn_rt_jupyter_server::domain::server::{Content, ContentModel, KernelProvisioner};
use dyn_rt_md_uri_router_kernel::adapters::kernel::{
    MdUriRouterKernelProvisioner, compose_in_process_server,
};
use dyn_rt_rust_fn_kernel::adapters::kernel::register_on as register_fn_on;
use dyn_rt_rust_fn_kernel::application::kernel::{FnContext, FnRegistry};
use dyn_rt_test_support::{TestReport, new_test_title};

use crate::common::{
    error_text, lookup_cell, registry_with_basics_fns, registry_with_ref, reply_status, result_text,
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
                let provisioner = JsonPathRouterProvisioner::new(registry_with_ref());
                let spec = JsonPathRouterProvisioner::spec();
                let specs = provisioner.list_specs().unwrap();
                format!(
                    "{}|{}|{}|{}",
                    spec.name,
                    specs.len(),
                    spec.metadata.get_str("authority").unwrap_or(""),
                    JSONPATH_ROUTER_URI_PATTERN
                )
            },
            "jsonpath-router|1|jsonpath-router-kernel|dynrt://jsonpath-router-kernel/**",
            test_title = "spec(): name jsonpath-router + uri_patterns/formats/authority metadata"
        ),
        case!(
            || {
                let provisioner = JsonPathRouterProvisioner::new(registry_with_ref());
                let backend = provisioner.launch(JSONPATH_ROUTER_SPEC_NAME, None).unwrap();
                let info = backend.info();
                let unknown = provisioner.launch("other", None);
                format!("{}|{}", info.implementation, unknown.is_err())
            },
            "jsonpath-router-kernel|true",
            test_title = "launch jsonpath-router ok; unknown spec -> UnknownKernel"
        ),
        case!(
            || {
                // register_on seeds the md-uri-router provisioner: dynrt spec +
                // jsonpath-router + rust-fn listed; registry has the pattern
                let router_provisioner = MdUriRouterKernelProvisioner::new();
                let jp_provisioner = JsonPathRouterProvisioner::new(registry_with_ref());
                register_on(&router_provisioner, &jp_provisioner);
                register_fn_on(
                    &router_provisioner,
                    Arc::new(registry_with_basics_fns()),
                    FnContext::new(),
                );
                let server = compose_in_process_server(router_provisioner.clone());
                wire_router(&server, &jp_provisioner);
                let specs = server.kernels.list_specs().unwrap();
                let names: Vec<String> = specs.iter().map(|s| s.name.clone()).collect();
                names.join(",")
            },
            "dynrt,jsonpath-router,rust-fn",
            test_title =
                "register_on + wire_router: server lists dynrt + jsonpath-router + rust-fn specs"
        ),
        case!(
            || {
                // END-TO-END: lookup cell -> dynrt router -> jsonpath-router
                // middleware -> (resolved invoke injected) -> dynrt router ->
                // rust-fn leaf -> 42
                let router_provisioner = MdUriRouterKernelProvisioner::new();
                let jp_provisioner = JsonPathRouterProvisioner::new(registry_with_ref());
                register_on(&router_provisioner, &jp_provisioner);
                register_fn_on(
                    &router_provisioner,
                    Arc::new(registry_with_basics_fns()),
                    FnContext::new(),
                );
                let server = compose_in_process_server(router_provisioner);
                wire_router(&server, &jp_provisioner);
                let client =
                    JupyterClient::new(InProcessTransport::new(server), "client-session", "tester");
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
                let outcome = client
                    .execute(
                        &session.kernel.id,
                        &lookup_cell("$.refs.add"),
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
                "e2e: lookup cell '$.refs.add' resolves to the add invoke and executes -> 42"
        ),
        case!(
            || {
                // e2e error: unknown lookup key -> in-band error, nothing executed
                let router_provisioner = MdUriRouterKernelProvisioner::new();
                let jp_provisioner = JsonPathRouterProvisioner::new(registry_with_ref());
                register_on(&router_provisioner, &jp_provisioner);
                register_fn_on(
                    &router_provisioner,
                    Arc::new(FnRegistry::new()),
                    FnContext::new(),
                );
                let server = compose_in_process_server(router_provisioner);
                wire_router(&server, &jp_provisioner);
                let client =
                    JupyterClient::new(InProcessTransport::new(server), "client-session", "tester");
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
                let outcome = client
                    .execute(
                        &session.kernel.id,
                        &lookup_cell("$.refs.unknown"),
                        "cell-1",
                        &session.id,
                    )
                    .unwrap();
                let status = reply_status(&outcome.reply).unwrap();
                let errs: Vec<String> = outcome
                    .outputs
                    .iter()
                    .filter(|m| m.envelope.header.msg_type == msg::ERROR)
                    .filter_map(error_text)
                    .collect();
                format!("{}|{}", status, errs.join(","))
            },
            "error|no reference matches key '$.refs.unknown'",
            test_title = "e2e: unknown lookup key -> error reply with UnknownReference evalue"
        ),
    ];
    let mut report = TestReport::new(
        "jsonpath_router_adapter_cases",
        "jsonpath-router-kernel adapters: provisioner + register_on + wire_router + e2e (src/adapters/kernel.rs)",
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
