//! Data-driven suite for src/adapters/kernel/mod.rs (ADR 0004/0009):
//! KeyRouterProvisioner spec/launch + register_on + wire_router, and full
//! end-to-end flows: DefaultJupyterClient -> DefaultJupyterServer -> md-uri-router (dynrt)
//! -> key-router-kernel (middleware) -> back to dynrt -> fn-kernel (leaf)
//! executing the resolved invoke directive — once with a jsonpath key, once
//! with a plain hashmap key.

use std::sync::Arc;

use dyn_rt_fn_kernel::adapters::kernel::register_on as register_fn_on;
use dyn_rt_fn_kernel::adapters::registry::DefaultFnRegistry;
use dyn_rt_fn_kernel::domain::ctx::FnContext;
use dyn_rt_jupyter_client::DefaultJupyterClient;
use dyn_rt_jupyter_client::adapters::client::local::LocalTransport;
use dyn_rt_jupyter_protocol::domain::msg;
use dyn_rt_jupyter_server::domain::server::{Content, ContentModel, KernelProvisioner};
use dyn_rt_key_router_kernel::adapters::kernel::{
    KEY_ROUTER_SPEC_NAME, KEY_ROUTER_URI_PATTERN, KeyRouterProvisioner, register_on, wire_router,
};
use dyn_rt_key_router_kernel::adapters::registry::DefaultLookupRegistry;
use dyn_rt_key_router_kernel::domain::kernel::{
    HASHMAP_PROCESSOR, JSONPATH_PROCESSOR, LookupKey, ResolvedDirective,
};
use dyn_rt_key_router_kernel::domain::processor::LookupRegistry;
use dyn_rt_md_uri_router_kernel::adapters::kernel::{
    MdUriRouterKernelProvisioner, compose_local_server,
};
use dyn_rt_test_support::{TestReport, new_test_title};
use std::future::Future;
use std::pin::Pin;

use crate::common::{
    ADD_INVOKE_BODY, error_text, lookup_cell, lookup_cell_typed, registry_with_basics_fns,
    reply_status, result_text,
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

/// Composes the full in-process stack and returns (client, session).
async fn e2e_stack(
    lookups: Arc<dyn LookupRegistry>,
) -> (
    DefaultJupyterClient<LocalTransport>,
    dyn_rt_jupyter_server::domain::server::SessionModel,
) {
    let router_provisioner = MdUriRouterKernelProvisioner::new();
    let kr_provisioner = KeyRouterProvisioner::new(lookups);
    register_on(&router_provisioner, &kr_provisioner);
    register_fn_on(
        &router_provisioner,
        Arc::new(registry_with_basics_fns()),
        FnContext::new(),
    );
    let server = compose_local_server(router_provisioner);
    wire_router(&server.kernels, &kr_provisioner);
    let client = DefaultJupyterClient::new(LocalTransport::new(server), "client-session", "tester");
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
    (client, session)
}

#[tokio::test]
async fn adapter_cases() {
    let test_data: Vec<Case> = vec![
        case!(
            async {
                {
                    let provisioner =
                        KeyRouterProvisioner::new(Arc::new(DefaultLookupRegistry::new()));
                    let spec = KeyRouterProvisioner::spec();
                    let specs = provisioner.list_specs().unwrap();
                    format!(
                        "{}|{}|{}|{}",
                        spec.name,
                        specs.len(),
                        spec.metadata.get_str("authority").unwrap_or(""),
                        KEY_ROUTER_URI_PATTERN
                    )
                }
            },
            "key-router|1|key-router-kernel|dynrt://key-router-kernel/**",
            test_title = "spec(): name key-router + uri_patterns/authority metadata"
        ),
        case!(
            async {
                {
                    let provisioner =
                        KeyRouterProvisioner::new(Arc::new(DefaultLookupRegistry::new()));
                    let backend = provisioner
                        .launch(KEY_ROUTER_SPEC_NAME, None)
                        .await
                        .unwrap();
                    let info = backend.info();
                    let unknown = provisioner.launch("other", None).await;
                    format!("{}|{}", info.implementation, unknown.is_err())
                }
            },
            "key-router-kernel|true",
            test_title = "launch key-router ok; unknown spec -> UnknownKernel"
        ),
        case!(
            async {
                {
                    // register_on + wire_router: server lists dynrt + key-router + fn
                    let router_provisioner = MdUriRouterKernelProvisioner::new();
                    let lookups: Arc<dyn LookupRegistry> = Arc::new(DefaultLookupRegistry::new());
                    lookups
                        .register_new(
                            JSONPATH_PROCESSOR,
                            "add-ref",
                            LookupKey::new("$.refs.add".to_string()),
                            ResolvedDirective::new(
                                "toml",
                                "dynrt://fn-kernel/invoke",
                                ADD_INVOKE_BODY,
                            ),
                        )
                        .unwrap();
                    let kr_provisioner = KeyRouterProvisioner::new(lookups);
                    register_on(&router_provisioner, &kr_provisioner);
                    register_fn_on(
                        &router_provisioner,
                        Arc::new(DefaultFnRegistry::new()),
                        FnContext::new(),
                    );
                    let server = compose_local_server(router_provisioner.clone());
                    wire_router(&server.kernels, &kr_provisioner);
                    let specs = server.kernels.list_specs().unwrap();
                    let names: Vec<String> = specs.iter().map(|s| s.name.clone()).collect();
                    names.join(",")
                }
            },
            "dynrt,key-router,fn",
            test_title = "register_on + wire_router: server lists dynrt + key-router + fn specs"
        ),
        case!(
            async {
                {
                    // E2E jsonpath: lookup cell '$.refs.add' -> add invoke -> 42
                    let lookups: Arc<dyn LookupRegistry> = Arc::new(DefaultLookupRegistry::new());
                    lookups
                        .register_new(
                            JSONPATH_PROCESSOR,
                            "add-ref",
                            LookupKey::new("$.refs.add".to_string()),
                            ResolvedDirective::new(
                                "toml",
                                "dynrt://fn-kernel/invoke",
                                ADD_INVOKE_BODY,
                            ),
                        )
                        .unwrap();
                    let (client, session) = e2e_stack(lookups).await;
                    let outcome = client
                        .execute(
                            &session.kernel.id,
                            &lookup_cell_typed(JSONPATH_PROCESSOR, "\"$.refs.add\""),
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
            test_title = "e2e: jsonpath lookup cell resolves to the add invoke and executes -> 42"
        ),
        case!(
            async {
                {
                    // E2E hashmap: lookup cell with key 42 (no type) -> add invoke -> 42
                    let lookups: Arc<dyn LookupRegistry> = Arc::new(DefaultLookupRegistry::new());
                    lookups
                        .register_new(
                            HASHMAP_PROCESSOR,
                            "answer",
                            LookupKey::new(42i64),
                            ResolvedDirective::new(
                                "toml",
                                "dynrt://fn-kernel/invoke",
                                ADD_INVOKE_BODY,
                            ),
                        )
                        .unwrap();
                    let (client, session) = e2e_stack(lookups).await;
                    let outcome = client
                        .execute(
                            &session.kernel.id,
                            &lookup_cell("42"),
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
                    format!("{}|{}", status, results.join(","))
                }
            },
            "ok|42",
            test_title = "e2e: default hashmap lookup with numeric key 42 -> 42"
        ),
        case!(
            async {
                {
                    // E2E error: unknown key -> in-band UnknownReference
                    let lookups: Arc<dyn LookupRegistry> = Arc::new(DefaultLookupRegistry::new());
                    let (client, session) = e2e_stack(lookups).await;
                    let outcome = client
                        .execute(
                            &session.kernel.id,
                            &lookup_cell("\"$.nope\""),
                            "cell-1",
                            &session.id,
                        )
                        .await
                        .unwrap();
                    let status = reply_status(&outcome.reply).unwrap();
                    let errs: Vec<String> = outcome
                        .outputs
                        .iter()
                        .filter(|m| m.envelope.header.msg_type == msg::ERROR)
                        .filter_map(error_text)
                        .collect();
                    format!("{}|{}", status, errs.join(","))
                }
            },
            "error|no reference matches key '$.nope'",
            test_title = "e2e: unknown lookup key -> error reply with UnknownReference evalue"
        ),
    ];
    let mut report = TestReport::new(
        "key_router_adapter_cases",
        "key-router-kernel adapters: provisioner + register_on + wire_router + e2e (src/adapters/kernel.rs)",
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
