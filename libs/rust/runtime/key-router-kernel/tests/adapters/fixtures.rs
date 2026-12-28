//! Data-driven suite over the shared `libs/testdata/key-router-kernel/*.ipynb`
//! fixtures (ADR 0004 tier 2): each fixture's code cell is executed through
//! `DefaultKeyRouterKernel` over a stub `KernelRouter`, and the typed-builder
//! equivalent (`LookupPayload::to_directive`/`to_fence`) must route the SAME
//! cell — showcasing that the wire format (toml/json) and the construction path
//! (raw fixture vs typed builders) work the same way.

use std::sync::Arc;

use dyn_rt_jupyter_protocol::domain::msg;
use dyn_rt_jupyter_server::domain::server::{ExecutionContext, KernelBackend};
use dyn_rt_key_router_kernel::adapters::directives::LookupPayload;
use dyn_rt_key_router_kernel::adapters::kernel::DefaultKeyRouterKernel;
use dyn_rt_key_router_kernel::domain::processor::LookupRegistry;
use dyn_rt_md_directive::application::extract;
use dyn_rt_test_support::{TestReport, new_test_title};
use std::future::Future;
use std::pin::Pin;

use crate::common::{
    StubRouter, code_cell_of, error_text, execute_request_flags, registry_with_hashmap_key,
    registry_with_jsonpath_ref, reply_status,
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

/// Runs `code` through a fresh DefaultKeyRouterKernel with `registry` and a
/// stub router; summarizes as `status|routed_to|injected|<error>` where
/// `injected` says whether the forwarded cell carries the resolved
/// `dynrt://fn-kernel/invoke` fence.
async fn run_cell(code: &str, registry: Arc<dyn LookupRegistry>) -> String {
    let router = Arc::new(StubRouter::new());
    let mut kernel = DefaultKeyRouterKernel::new(registry, Some(router.clone()));
    let request = execute_request_flags(code, "cell-1", false);
    let reply = kernel
        .handle(&request, &ExecutionContext::default())
        .await
        .unwrap();
    let status = reply_status(reply.reply.as_ref().unwrap()).unwrap();
    let routed = router.routed.lock().unwrap();
    let (routed_to, forwarded) = routed
        .first()
        .map(|(name, code)| (name.clone(), code.clone()))
        .unwrap_or_default();
    let injected = extract(&forwarded)
        .map(|set| {
            set.as_slice()
                .iter()
                .any(|d| d.uri.to_uri_string() == "dynrt://fn-kernel/invoke")
        })
        .unwrap_or(false);
    let error = reply
        .broadcasts
        .iter()
        .filter(|m| m.envelope.header.msg_type == msg::ERROR)
        .find_map(error_text)
        .unwrap_or_default();
    format!("{status}|{routed_to}|{injected}|{error}")
}

#[tokio::test]
async fn fixture_cases() {
    let test_data: Vec<Case> = vec![
        case!(
            async {
                run_cell(
                    &code_cell_of("lookup-hashmap.ipynb").1,
                    registry_with_hashmap_key(),
                )
                .await
            },
            "ok|dynrt|true|",
            test_title = "lookup-hashmap.ipynb (number key 42, default processor) -> resolved directive injected, routed to dynrt"
        ),
        case!(
            async {
                run_cell(
                    &code_cell_of("lookup-jsonpath.ipynb").1,
                    registry_with_jsonpath_ref(),
                )
                .await
            },
            "ok|dynrt|true|",
            test_title = "lookup-jsonpath.ipynb (type=jsonpath key=$.refs.add) -> resolved + routed to dynrt"
        ),
        case!(
            async {
                {
                    // same lookup as lookup-jsonpath.ipynb but json wire format
                    let json = run_cell(
                        &code_cell_of("lookup-jsonpath-json.ipynb").1,
                        registry_with_jsonpath_ref(),
                    )
                    .await;
                    let toml = run_cell(
                        &code_cell_of("lookup-jsonpath.ipynb").1,
                        registry_with_jsonpath_ref(),
                    )
                    .await;
                    format!("{json}|{toml}")
                }
            },
            "ok|dynrt|true||ok|dynrt|true|",
            test_title =
                "lookup-jsonpath-json.ipynb (json format) resolves the same as the toml fixture"
        ),
        case!(
            async {
                run_cell(
                    &code_cell_of("lookup-unknown-key.ipynb").1,
                    registry_with_jsonpath_ref(),
                )
                .await
            },
            "error||false|no reference matches key '$.refs.missing'",
            test_title =
                "lookup-unknown-key.ipynb -> UnknownReference in-band error, nothing routed"
        ),
        case!(
            async {
                run_cell(
                    &code_cell_of("lookup-unknown-processor.ipynb").1,
                    registry_with_jsonpath_ref(),
                )
                .await
            },
            "error||false|unknown lookup processor type: 'kafka'",
            test_title = "lookup-unknown-processor.ipynb -> UnknownProcessor error"
        ),
        case!(
            async {
                {
                    // typed-builder equivalent of lookup-jsonpath.ipynb routes the SAME cell
                    let fixture_code = code_cell_of("lookup-jsonpath.ipynb").1;
                    let fixture_outcome =
                        run_cell(&fixture_code, registry_with_jsonpath_ref()).await;
                    let typed_cell = LookupPayload::jsonpath("$.refs.add")
                        .to_fence("toml")
                        .unwrap();
                    let typed_outcome = run_cell(&typed_cell, registry_with_jsonpath_ref()).await;
                    format!(
                        "{fixture_outcome}|{typed_outcome}|{}",
                        fixture_outcome == typed_outcome
                    )
                }
            },
            "ok|dynrt|true||ok|dynrt|true||true",
            test_title = "fixture cell == typed LookupPayload-built cell (jsonpath lookup)"
        ),
        case!(
            async {
                {
                    // typed-builder equivalent of lookup-hashmap.ipynb
                    let fixture_outcome = run_cell(
                        &code_cell_of("lookup-hashmap.ipynb").1,
                        registry_with_hashmap_key(),
                    )
                    .await;
                    let typed_cell = LookupPayload::hashmap(&42i64)
                        .unwrap()
                        .to_fence("toml")
                        .unwrap();
                    let typed_outcome = run_cell(&typed_cell, registry_with_hashmap_key()).await;
                    format!(
                        "{fixture_outcome}|{typed_outcome}|{}",
                        fixture_outcome == typed_outcome
                    )
                }
            },
            "ok|dynrt|true||ok|dynrt|true||true",
            test_title = "fixture cell == typed LookupPayload-built cell (hashmap number key)"
        ),
    ];
    let mut report = TestReport::new(
        "key_router_ipynb_fixture_cases",
        "key-router-kernel adapters: shared .ipynb fixtures (libs/testdata/key-router-kernel/) executed through DefaultKeyRouterKernel; typed-builder cells route the same (src/adapters/kernel/default.rs + src/adapters/directives.rs)",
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
