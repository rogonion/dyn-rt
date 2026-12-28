//! Data-driven suite for src/adapters/kernel/default.rs (ADR 0004/0009):
//! DefaultFnKernel handle() (the composite FnKernel port's default execute_cell)
//! over invoke + ctx directives, silent flag, errors, direct invoke().

use std::sync::Arc;

use dyn_rt_reflect::{EntityMap, Reflect, box_reflect, entity_map};

use dyn_rt_fn_kernel::adapters::kernel::DefaultFnKernel;
use dyn_rt_fn_kernel::domain::ctx::FnContext;
use dyn_rt_fn_kernel::domain::kernel::register_fn;
use dyn_rt_jupyter_protocol::application::execute_request;
use dyn_rt_jupyter_protocol::domain::msg;
use dyn_rt_jupyter_server::domain::server::{ExecutionContext, KernelBackend};
use dyn_rt_test_support::{TestReport, new_test_title};
use std::future::Future;
use std::pin::Pin;

use crate::common::{
    cell, cell2, error_text, invoke_cell_add, registry_with_basics, registry_with_ctx_reader,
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

async fn run_cell(kernel: &mut DefaultFnKernel, code: &str) -> (String, Vec<String>) {
    let req = execute_request(code, "cell-1", "s1", "tester");
    let reply = kernel
        .handle(&req, &ExecutionContext::default())
        .await
        .unwrap();
    let status = reply_status(reply.reply.as_ref().unwrap()).unwrap();
    let texts: Vec<String> = reply
        .broadcasts
        .iter()
        .filter_map(|m| {
            if m.envelope.header.msg_type == msg::EXECUTE_RESULT {
                result_text(m)
            } else if m.envelope.header.msg_type == msg::ERROR {
                error_text(m).map(|e| format!("ERR:{e}"))
            } else {
                None
            }
        })
        .collect();
    (status, texts)
}

#[tokio::test]
async fn fn_kernel_cases() {
    let test_data: Vec<Case> = vec![
        case!(
            async {
                {
                    let mut kernel =
                        DefaultFnKernel::new(Some(Arc::new(registry_with_basics())), None);
                    let (status, texts) = run_cell(&mut kernel, &invoke_cell_add()).await;
                    format!("{status}|{}|{}", texts.join(","), kernel.execution_count())
                }
            },
            "ok|42|1",
            test_title = "invoke directive executes the registered fn -> execute_result 42"
        ),
        case!(
            async {
                {
                    // ctx/set then invoke read_ctx in ONE cell: both processed in order
                    let mut kernel =
                        DefaultFnKernel::new(Some(Arc::new(registry_with_ctx_reader())), None);
                    let code = cell2(
                        "dynrt://fn-kernel/ctx/set",
                        "key = \"answer\"\nvalue = 42\n",
                        "dynrt://fn-kernel/invoke",
                        "fn_name = \"read_ctx\"\n",
                    );
                    let (status, texts) = run_cell(&mut kernel, &code).await;
                    format!("{status}|{}", texts.join(","))
                }
            },
            "ok|42,42",
            test_title =
                "multi-op cell: ctx/set then invoke in one execution, ctx visible to the fn"
        ),
        case!(
            async {
                {
                    let mut kernel =
                        DefaultFnKernel::new(Some(Arc::new(registry_with_basics())), None);
                    let code = cell("dynrt://fn-kernel/ctx/get", "key = \"missing\"\n");
                    let (status, texts) = run_cell(&mut kernel, &code).await;
                    format!("{status}|{}", texts.join(","))
                }
            },
            "error|ERR:ctx error: ctx has no key 'missing'",
            test_title = "ctx/get on a missing key -> in-band error broadcast + error status"
        ),
        case!(
            async {
                {
                    let mut kernel =
                        DefaultFnKernel::new(Some(Arc::new(registry_with_basics())), None);
                    let code = cell2(
                        "dynrt://fn-kernel/ctx/set",
                        "key = \"k\"\nvalue = \"v\"\n",
                        "dynrt://fn-kernel/ctx/keys",
                        "",
                    );
                    let (status, texts) = run_cell(&mut kernel, &code).await;
                    format!("{status}|{}", texts.join(","))
                }
            },
            "ok|v,[k]",
            test_title = "ctx/set then ctx/keys in one cell"
        ),
        case!(
            async {
                {
                    let mut kernel =
                        DefaultFnKernel::new(Some(Arc::new(registry_with_basics())), None);
                    let code = cell("dynrt://fn-kernel/invoke", "fn_name = \"nope\"\n");
                    let (status, texts) = run_cell(&mut kernel, &code).await;
                    format!("{status}|{}", texts.join(","))
                }
            },
            "error|ERR:unknown fn: nope",
            test_title = "invoke of unknown fn -> UnknownFn error (not wrapped: resolution failed before any fn ran)"
        ),
        case!(
            async {
                {
                    // silent=true suppresses broadcasts but still executes + replies
                    let mut kernel =
                        DefaultFnKernel::new(Some(Arc::new(registry_with_basics())), None);
                    let req = {
                        let mut m = execute_request(&invoke_cell_add(), "cell-1", "s1", "tester");
                        let content = m
                            .envelope
                            .content
                            .reflect_as_any()
                            .downcast_ref::<EntityMap>()
                            .unwrap()
                            .clone();
                        let mut c = content.clone();
                        c.insert("silent", box_reflect(true));
                        m.envelope.content = box_reflect(c);
                        m
                    };
                    let reply = kernel
                        .handle(&req, &ExecutionContext::default())
                        .await
                        .unwrap();
                    let status = reply_status(reply.reply.as_ref().unwrap()).unwrap();
                    format!("{status}|{}", reply.broadcasts.len())
                }
            },
            "ok|0",
            test_title = "silent execute: no broadcasts, still an ok execute_reply"
        ),
        case!(
            async {
                {
                    let registry = Arc::new(registry_with_basics());
                    let ctx = FnContext::new();
                    let kernel = DefaultFnKernel::new(Some(registry.clone()), Some(ctx.clone()));
                    // manage the shared registry AFTER kernel construction
                    register_fn(
                        registry.as_ref(),
                        "triple",
                        |args: &EntityMap, _c: &FnContext| {
                            let x = args
                                .get("x")
                                .and_then(|v| v.reflect_scalar_i64())
                                .unwrap_or(0);
                            Ok(box_reflect(x * 3))
                        },
                    );
                    let args = entity_map! { "x" => box_reflect(7i64) };
                    let v = kernel.invoke("triple", &args).unwrap();
                    format!("{:?}", v.reflect_scalar_i64())
                }
            },
            "Some(21)",
            test_title = "registry() lets a program register fns after the kernel exists; invoke() is in-process"
        ),
        case!(
            async {
                {
                    let mut kernel = DefaultFnKernel::new(None, None);
                    let (status, texts) = run_cell(&mut kernel, "no directives here\n").await;
                    format!("{status}|{}", texts.join(","))
                }
            },
            "error|ERR:invoke parse error: no dynrt://fn-kernel/* directive in cell",
            test_title = "cell without our directive -> InvokeParse error"
        ),
    ];
    let mut report = TestReport::new(
        "fn_kernel_cases",
        "fn-kernel application: DefaultFnKernel handle() over invoke/ctx directives (src/application/kernel/fn_kernel.rs)",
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
