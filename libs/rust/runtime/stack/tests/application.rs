// Reflect values are not Send/Sync — fine for the single-threaded in-process server.
#![allow(clippy::arc_with_non_send_sync)]

//! Test suite for the application layer (ADR 0009): tests/application.rs
//! mirrors src/application.rs.
//!
//! Data-driven suite for src/application.rs (ADR 0004/0009):
//! compose_default_stack / StackBuilder — the default kernel set (dynrt +
//! fn + key-router), end-to-end execution through the stack's client (fn
//! directive from a shared .ipynb fixture, and a key-router lookup cell),
//! and each override seam (with_provisioner / with_server / with_client /
//! with_fn_registry / with_key_registry).

#[path = "common/mod.rs"]
mod common;

use std::sync::Arc;

use dyn_rt_fn_kernel::adapters::kernel::register_on as register_fn_on;
use dyn_rt_fn_kernel::domain::ctx::FnContext;
use dyn_rt_fn_kernel::domain::kernel::FnRegistry;
use dyn_rt_jupyter_client::DefaultJupyterClient;
use dyn_rt_jupyter_client::adapters::client::local::LocalTransport;
use dyn_rt_jupyter_client::domain::client::Client;
use dyn_rt_jupyter_protocol::domain::msg;
use dyn_rt_jupyter_server::adapters::server::{DefaultKernelManager, InMemoryContentsService};
use dyn_rt_jupyter_server::domain::server::{Content, ContentModel};
use dyn_rt_key_router_kernel::domain::kernel::{HASHMAP_PROCESSOR, LookupKey, ResolvedDirective};
use dyn_rt_key_router_kernel::domain::processor::LookupRegistry;
use dyn_rt_md_uri_router_kernel::adapters::kernel::MdUriRouterKernelProvisioner;
use dyn_rt_stack::{StackBuilder, compose_default_stack};
use dyn_rt_test_support::{TestReport, new_test_title};
use std::future::Future;
use std::pin::Pin;

use crate::common::{
    code_cell_of, error_text, lookup_cell, manip_code_cell_of, register_basics,
    registry_with_basics, reply_status, result_text,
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

/// Saves an empty notebook and opens a session on the stack's client;
/// returns (client, session).
async fn open_demo_session(
    stack: &dyn_rt_stack::Stack,
) -> (
    Arc<dyn Client>,
    dyn_rt_jupyter_server::domain::server::SessionModel,
) {
    let client = stack.client();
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

/// Executes `code` through the stack's client on the demo session and
/// summarizes as `kernel|status|results|error`.
async fn run_cell(stack: &dyn_rt_stack::Stack, code: &str) -> String {
    let (client, session) = open_demo_session(stack).await;
    let outcome = client
        .execute(&session.kernel.id, code, "cell-1", &session.id)
        .await
        .unwrap();
    let status = reply_status(&outcome.reply).unwrap_or_default();
    let results: Vec<String> = outcome
        .outputs
        .iter()
        .filter(|m| m.envelope.header.msg_type == msg::EXECUTE_RESULT)
        .filter_map(result_text)
        .collect();
    let error = outcome
        .outputs
        .iter()
        .filter(|m| m.envelope.header.msg_type == msg::ERROR)
        .find_map(error_text)
        .unwrap_or_default();
    format!(
        "{}|{}|{}|{}",
        session.kernel.name,
        status,
        results.join(","),
        error
    )
}

/// Sorted kernelspec names served by the stack's server.
async fn spec_names(stack: &dyn_rt_stack::Stack) -> String {
    let mut names: Vec<String> = stack
        .client()
        .list_kernel_specs()
        .await
        .unwrap()
        .iter()
        .map(|s| s.name.clone())
        .collect();
    names.sort();
    names.join(",")
}

#[tokio::test]
async fn default_stack_cases() {
    let test_data: Vec<Case> = vec![
        case!(
            async {
                let stack = compose_default_stack();
                format!(
                    "{}|{}|{}",
                    spec_names(&stack).await,
                    stack.client().session(),
                    stack.client().username()
                )
            },
            "dynrt,fn,key-router|dyn-rt-stack|dyn-rt",
            test_title = "default stack serves dynrt + fn + key-router specs with the default client identity"
        ),
        case!(
            async {
                let stack = compose_default_stack();
                let registry = stack.fn_registry().expect("fn registry handle");
                register_basics(registry.as_ref());
                let (_id, code) = code_cell_of("invoke-add.ipynb");
                run_cell(&stack, &code).await
            },
            "dynrt|ok|5|",
            test_title = "e2e: fn_registry handle registers add; fixture invoke-add.ipynb executes through client -> server -> dynrt -> fn -> 5"
        ),
        case!(
            async {
                let stack = compose_default_stack();
                let registry = stack.fn_registry().expect("fn registry handle");
                register_basics(registry.as_ref());
                let (_id, code) = code_cell_of("invoke-nested.ipynb");
                run_cell(&stack, &code).await
            },
            "dynrt|ok|44|",
            test_title = "e2e: fixture invoke-nested.ipynb (invocation arg double(21)) -> 44"
        ),
        case!(
            async {
                let stack = compose_default_stack();
                let registry = stack.fn_registry().expect("fn registry handle");
                register_basics(registry.as_ref());
                // key-router lookup cell: hashmap key 42 -> registered add invoke
                let lookups = stack.key_registry().expect("key registry handle");
                lookups
                    .register_new(
                        HASHMAP_PROCESSOR,
                        "answer-ref",
                        LookupKey::new(42i64),
                        ResolvedDirective::new(
                            "toml",
                            "dynrt://fn-kernel/invoke",
                            "fn_name = \"add\"\n\n[arguments.a]\ntype = \"value\"\nvalue = 20\n\n[arguments.b]\ntype = \"value\"\nvalue = 22\n",
                        ),
                    )
                    .unwrap();
                run_cell(&stack, &lookup_cell("42")).await
            },
            "dynrt|ok|42|",
            test_title = "e2e: key_registry handle registers lookup 42; lookup cell routes dynrt -> key-router -> dynrt -> fn -> 42"
        ),
        case!(
            async {
                // default stack registers the manipulation.* fns on the shared
                // fn registry — a manipulation fixture cell runs end-to-end
                let stack = compose_default_stack();
                let (_id, code) = manip_code_cell_of("doc-set-get.ipynb");
                run_cell(&stack, &code).await
            },
            "dynrt|ok|1,{a:1,b:{c:2}}|",
            test_title = "e2e: default stack runs a manipulation-kernel fixture cell (doc.set + doc.get via fn-kernel invoke) -> dynrt|ok|1,{a:1,b:{c:2}}"
        ),
        case!(
            async {
                // fn_context(): the default stack exposes the shared session ctx;
                // a custom provisioner wires its own (None here)
                let stack = compose_default_stack();
                let shared = stack.fn_context().map(|c| {
                    c.set("k", dyn_rt_reflect::box_reflect(1i64));
                    c.get("k").is_some()
                });
                let custom = StackBuilder::new()
                    .with_provisioner(MdUriRouterKernelProvisioner::new())
                    .build();
                format!(
                    "{}|{}",
                    shared.unwrap_or(false),
                    custom.fn_context().is_some()
                )
            },
            "true|false",
            test_title = "fn_context(): default stack shares the session ctx (set in-program, readable); custom provisioner -> None"
        ),
        case!(
            async {
                // with_provisioner: take over the kernel set — only fn registered
                let provisioner = MdUriRouterKernelProvisioner::new();
                register_fn_on(
                    &provisioner,
                    Arc::new(registry_with_basics()),
                    FnContext::new(),
                );
                let stack = StackBuilder::new().with_provisioner(provisioner).build();
                let (_id, code) = code_cell_of("invoke-add.ipynb");
                format!(
                    "{}|{}",
                    spec_names(&stack).await,
                    run_cell(&stack, &code).await
                )
            },
            "dynrt,fn|dynrt|ok|5|",
            test_title = "with_provisioner override: custom provisioner served as-is (no key-router), fn directive still executes"
        ),
        case!(
            async {
                // with_server: a DefaultJupyterServer with custom sub-parts is driven as-is
                let provisioner = MdUriRouterKernelProvisioner::new();
                register_fn_on(
                    &provisioner,
                    Arc::new(registry_with_basics()),
                    FnContext::new(),
                );
                let concrete = dyn_rt_jupyter_server::adapters::server::default_server::DefaultJupyterServer::with_parts(
                    InMemoryContentsService::new(),
                    DefaultKernelManager::new(Box::new(provisioner.clone())),
                );
                provisioner.set_router(Arc::new(
                    dyn_rt_md_uri_router_kernel::adapters::kernel::ServerKernelRouter::new(
                        concrete.kernels.clone(),
                    ),
                ));
                let server: Arc<dyn dyn_rt_jupyter_server::domain::server::Server> =
                    Arc::new(concrete);
                let stack = StackBuilder::new().with_server(server.clone()).build();
                let is_same_server = Arc::ptr_eq(&stack.server(), &server);
                let (_id, code) = code_cell_of("invoke-add.ipynb");
                format!(
                    "{}|{}|{}",
                    is_same_server,
                    spec_names(&stack).await,
                    run_cell(&stack, &code).await
                )
            },
            "true|dynrt,fn|dynrt|ok|5|",
            test_title = "with_server override: custom server (with_parts) is the stack's server and is driven by the auto-built client"
        ),
        case!(
            async {
                // with_client: a custom client (own identity) replaces the default
                let inner = compose_default_stack();
                let client: Arc<dyn Client> = Arc::new(DefaultJupyterClient::new(
                    LocalTransport::new(inner.server()),
                    "custom-session",
                    "custom-user",
                ));
                let stack = StackBuilder::new().with_client(client).build();
                format!(
                    "{}|{}|{}",
                    stack.client().session(),
                    stack.client().username(),
                    spec_names(&stack).await
                )
            },
            "custom-session|custom-user|dynrt,fn,key-router",
            test_title =
                "with_client override: custom client identity, default server still composed"
        ),
        case!(
            async {
                // with_fn_registry / with_key_registry: the exact handles are exposed
                let fn_registry: Arc<dyn FnRegistry> = Arc::new(registry_with_basics());
                let key_registry: Arc<dyn LookupRegistry> = Arc::new(
                    dyn_rt_key_router_kernel::adapters::registry::DefaultLookupRegistry::new(),
                );
                let stack = StackBuilder::new()
                    .with_fn_registry(fn_registry.clone())
                    .with_key_registry(key_registry.clone())
                    .build();
                let same_fn = Arc::ptr_eq(&stack.fn_registry().unwrap(), &fn_registry);
                let same_key = Arc::ptr_eq(&stack.key_registry().unwrap(), &key_registry);
                let (_id, code) = code_cell_of("invoke-add.ipynb");
                format!("{}|{}|{}", same_fn, same_key, run_cell(&stack, &code).await)
            },
            "true|true|dynrt|ok|5|",
            test_title = "with_fn_registry/with_key_registry: same Arc handles exposed; default wiring registers fn spec with that registry (invoke executes)"
        ),
    ];
    let mut report = TestReport::new(
        "default_stack_cases",
        "dyn-rt-stack application.rs: compose_default_stack + StackBuilder overrides (src/application.rs)",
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
