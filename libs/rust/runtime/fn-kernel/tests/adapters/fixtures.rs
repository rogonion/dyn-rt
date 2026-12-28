//! Data-driven suite over the shared `libs/testdata/fn-kernel/*.ipynb` fixtures
//! (ADR 0004 tier 2): each fixture's code cell is executed through
//! `DefaultFnKernel`, and the typed-builder equivalent (FnCell/InvokePayload)
//! must produce the SAME outcome — showcasing that the wire format (toml /
//! json / yaml) and the construction path (raw fixture vs typed builders) work
//! the same way.

use std::sync::Arc;

use dyn_rt_fn_kernel::adapters::directives::{CtxOp, CtxPayload, FnCell, InvokePayload};
use dyn_rt_fn_kernel::adapters::kernel::DefaultFnKernel;
use dyn_rt_fn_kernel::domain::ctx::FnContext;
use dyn_rt_fn_kernel::domain::kernel::FnRegistry;
use dyn_rt_jupyter_protocol::application::execute_request;
use dyn_rt_jupyter_protocol::domain::msg;
use dyn_rt_jupyter_server::domain::server::{ExecutionContext, KernelBackend};
use dyn_rt_test_support::{TestReport, new_test_title};
use std::future::Future;
use std::pin::Pin;

use crate::common::{
    code_cell_of, error_text, registry_with_ctx_reader, reply_status, result_text,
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

/// Runs `code` through a fresh DefaultFnKernel sharing the basics+ctx-reader
/// registry, and summarizes the outcome as `status|result texts|error`.
async fn run_cell(code: &str) -> String {
    let registry: Arc<dyn FnRegistry> = Arc::new(registry_with_ctx_reader());
    let mut kernel = DefaultFnKernel::new(Some(registry), Some(FnContext::new()));
    let req = execute_request(code, "cell-1", "s1", "tester");
    let reply = kernel
        .handle(&req, &ExecutionContext::default())
        .await
        .unwrap();
    let status = reply_status(reply.reply.as_ref().unwrap()).unwrap();
    let results: Vec<String> = reply
        .broadcasts
        .iter()
        .filter(|m| m.envelope.header.msg_type == msg::EXECUTE_RESULT)
        .filter_map(result_text)
        .collect();
    let error = reply
        .broadcasts
        .iter()
        .filter(|m| m.envelope.header.msg_type == msg::ERROR)
        .find_map(error_text)
        .unwrap_or_default();
    format!("{status}|{}|{error}", results.join(","))
}

#[tokio::test]
async fn fixture_cases() {
    let test_data: Vec<Case> = vec![
        case!(
            async {
                {
                    let (_id, code) = code_cell_of("invoke-add.ipynb");
                    run_cell(&code).await
                }
            },
            "ok|5|",
            test_title = "invoke-add.ipynb (toml, value args) -> 5"
        ),
        case!(
            async {
                {
                    let (_id, code) = code_cell_of("invoke-nested.ipynb");
                    run_cell(&code).await
                }
            },
            "ok|44|",
            test_title = "invoke-nested.ipynb (invocation arg double(21)) -> 44"
        ),
        case!(
            async {
                {
                    // same invoke as invoke-add.ipynb but in json and yaml wire format
                    let json = run_cell(&code_cell_of("invoke-json.ipynb").1).await;
                    let yaml = run_cell(&code_cell_of("invoke-yaml.ipynb").1).await;
                    format!("{json}|{yaml}")
                }
            },
            "ok|5||ok|5|",
            test_title =
                "invoke-json.ipynb / invoke-yaml.ipynb: same invoke, other formats -> same 5"
        ),
        case!(
            async {
                {
                    let (_id, code) = code_cell_of("ctx-ops.ipynb");
                    run_cell(&code).await
                }
            },
            "ok|40,40,[answer]|",
            test_title = "ctx-ops.ipynb: ctx/set + invoke read_ctx + ctx/keys in one cell -> 40, 40, [answer]"
        ),
        case!(
            async {
                {
                    let (_id, code) = code_cell_of("unknown-fn.ipynb");
                    run_cell(&code).await
                }
            },
            "error||unknown fn: nope",
            test_title = "unknown-fn.ipynb -> error broadcast, status error"
        ),
        case!(
            async {
                {
                    let (_id, code) = code_cell_of("bad-args.ipynb");
                    let outcome = run_cell(&code).await;
                    // ArgError message mentions the unknown type
                    format!("{}", outcome.contains("unknown type 'mystery'"))
                }
            },
            "true",
            test_title = "bad-args.ipynb -> ArgError (unknown argument type)"
        ),
        case!(
            async {
                {
                    // typed-builder equivalent of invoke-add.ipynb produces the SAME outcome
                    let (_id, fixture_code) = code_cell_of("invoke-add.ipynb");
                    let fixture_outcome = run_cell(&fixture_code).await;
                    let typed_cell = FnCell::new()
                        .invoke(
                            &InvokePayload::new("add")
                                .arg_value("a", &2i64)
                                .unwrap()
                                .arg_value("b", &3i64)
                                .unwrap(),
                            "toml",
                        )
                        .unwrap()
                        .to_markdown();
                    let typed_outcome = run_cell(&typed_cell).await;
                    format!(
                        "{fixture_outcome}|{typed_outcome}|{}",
                        fixture_outcome == typed_outcome
                    )
                }
            },
            "ok|5||ok|5||true",
            test_title = "fixture cell == typed FnCell-built cell (invoke add 2+3 -> 5)"
        ),
        case!(
            async {
                {
                    // typed-builder equivalent of ctx-ops.ipynb produces the SAME outcome
                    let (_id, fixture_code) = code_cell_of("ctx-ops.ipynb");
                    let fixture_outcome = run_cell(&fixture_code).await;
                    let typed_cell = FnCell::new()
                        .ctx(
                            CtxOp::Set,
                            Some(&CtxPayload::set("answer", &40i64).unwrap()),
                            "toml",
                        )
                        .unwrap()
                        .invoke(&InvokePayload::new("read_ctx"), "toml")
                        .unwrap()
                        .ctx(CtxOp::Keys, None, "toml")
                        .unwrap()
                        .to_markdown();
                    let typed_outcome = run_cell(&typed_cell).await;
                    format!(
                        "{fixture_outcome}|{typed_outcome}|{}",
                        fixture_outcome == typed_outcome
                    )
                }
            },
            "ok|40,40,[answer]||ok|40,40,[answer]||true",
            test_title = "fixture cell == typed FnCell-built cell (ctx/set + invoke + ctx/keys)"
        ),
    ];
    let mut report = TestReport::new(
        "fn_ipynb_fixture_cases",
        "fn-kernel adapters: shared .ipynb fixtures (libs/testdata/fn-kernel/) executed through DefaultFnKernel; typed-builder cells produce the same outcomes (src/adapters/kernel/default.rs + src/adapters/directives.rs)",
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
