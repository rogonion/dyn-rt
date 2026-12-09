//! Data-driven suite for src/application/kernel/rust_fn_kernel.rs
//! (ADR 0004/0009): the RustFnKernel KernelBackend on `.ipynb` fixtures from
//! `libs/testdata/rust-fn-kernel/` — invoke execution, error outcomes, silent
//! mode, the external-registry scenario, and the raw-value invoke().

use std::sync::Arc;

use dyn_rt_jupyter_server::domain::server::{ExecutionContext, KernelBackend, KernelReply};
use dyn_rt_reflect::{EntityMap, Reflect, box_reflect, entity_map};
use dyn_rt_rust_fn_kernel_old::application::kernel::{FnRegistry, RustFnKernel};
use dyn_rt_test_support::{TestReport, new_test_title};

use crate::common::{
    code_cell_of, content_i64, content_str, execute_request_flags, kind_of, sample_registry,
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

fn run_fixture_cell(kernel: &mut RustFnKernel, fixture: &str, silent: bool) -> KernelReply {
    let (cell_id, code) = code_cell_of(fixture);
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

#[test]
fn rust_fn_kernel_cases() {
    let test_data: Vec<Case> = vec![
        case!(
            || {
                let kernel = RustFnKernel::new(Some(sample_registry()));
                let info = kernel.info();
                format!(
                    "{}|{}|{}",
                    info.implementation,
                    info.language_info.name,
                    info.banner.contains("add")
                )
            },
            "rust-fn-kernel|rust|true",
            test_title = "info reports the rust-fn kernel (banner lists registered fns)"
        ),
        case!(
            || {
                let mut kernel = RustFnKernel::new(Some(sample_registry()));
                let reply = run_fixture_cell(&mut kernel, "invoke-add.ipynb", false);
                format!("{}|{}", summarize(&reply), result_text(&reply))
            },
            "shell:execute_reply|ok|1|iopub:execute_result|5",
            test_title = "ipynb invoke-add: add(2,3) executes, execute_result renders 5"
        ),
        case!(
            || {
                let mut kernel = RustFnKernel::new(Some(sample_registry()));
                let reply = run_fixture_cell(&mut kernel, "invoke-nested.ipynb", false);
                format!("{}|{}", summarize(&reply), result_text(&reply))
            },
            "shell:execute_reply|ok|1|iopub:execute_result|HELLO ADA!",
            test_title = "ipynb invoke-nested: invocation arg shout(greet(ada)) = HELLO ADA!"
        ),
        case!(
            || {
                let mut kernel = RustFnKernel::new(Some(sample_registry()));
                let reply = run_fixture_cell(&mut kernel, "unknown-fn.ipynb", false);
                let summary = summarize(&reply);
                let evalue = content_str(&reply.broadcasts[0], "evalue");
                format!("{summary}|{evalue}")
            },
            "shell:execute_reply|error|1|iopub:error|unknown fn: nope",
            test_title = "ipynb unknown-fn: in-band error broadcast + error reply"
        ),
        case!(
            || {
                let mut kernel = RustFnKernel::new(Some(sample_registry()));
                let reply = run_fixture_cell(&mut kernel, "bad-args.ipynb", false);
                let summary = summarize(&reply);
                let evalue = content_str(&reply.broadcasts[0], "evalue");
                format!("{summary}|{evalue}")
            },
            "shell:execute_reply|error|1|iopub:error|argument error: argument 'x' has unknown type 'mystery' (expected value|invocation)",
            test_title = "ipynb bad-args: unknown arg type -> error reply"
        ),
        case!(
            || {
                let mut kernel = RustFnKernel::new(Some(sample_registry()));
                let reply = run_fixture_cell(&mut kernel, "invoke-add.ipynb", true);
                format!("{}|{}", summarize(&reply), reply.broadcasts.len())
            },
            "shell:execute_reply|ok|1||0",
            test_title = "silent=true suppresses the execute_result broadcast"
        ),
        case!(
            || {
                // external management: kernel default-initialized an INTERNAL
                // registry; the program registers through kernel.registry()
                let mut kernel = RustFnKernel::new(None);
                assert!(kernel.registry().is_empty());
                kernel.registry().register("add", |args: &EntityMap| {
                    Ok(box_reflect(
                        args.get_i64("a").unwrap() + args.get_i64("b").unwrap(),
                    ))
                });
                let reply = run_fixture_cell(&mut kernel, "invoke-add.ipynb", false);
                format!(
                    "{}|{}",
                    content_str(reply.reply.as_ref().unwrap(), "status"),
                    result_text(&reply)
                )
            },
            "ok|5",
            test_title =
                "registry() getter: fn registered externally on the internal registry runs"
        ),
        case!(
            || {
                // invoke() returns the RAW reflect value (downcast to i64)
                let kernel = RustFnKernel::new(Some(sample_registry()));
                let args = entity_map! { "a" => 40i64, "b" => 2i64 };
                let value = kernel.invoke("add", &args).unwrap();
                let n = value
                    .reflect_as_any()
                    .downcast_ref::<i64>()
                    .copied()
                    .unwrap_or(-1);
                format!("{}", n)
            },
            "42",
            test_title = "invoke() is the in-process path: raw native value, no message wrapping"
        ),
        case!(
            || {
                let registry: Arc<FnRegistry> = sample_registry();
                let k1 = RustFnKernel::new(Some(registry.clone()));
                let k2 = RustFnKernel::new(Some(registry.clone()));
                k1.registry()
                    .register("only-on-k1", |_args: &EntityMap| Ok(box_reflect(1i64)));
                format!("{}", k2.registry().contains("only-on-k1"))
            },
            "true",
            test_title = "two kernel instances sharing one Arc<FnRegistry> see the same fns"
        ),
        case!(
            || {
                let mut kernel = RustFnKernel::new(Some(sample_registry()));
                run_fixture_cell(&mut kernel, "invoke-add.ipynb", false);
                run_fixture_cell(&mut kernel, "invoke-add.ipynb", false);
                format!("{}", kernel.execution_count())
            },
            "2",
            test_title = "execution_count increments per execute_request"
        ),
    ];
    let mut report = TestReport::new(
        "rust_fn_kernel_cases",
        "rust-fn-kernel application rust_fn_kernel: RustFnKernel on libs/testdata/rust-fn-kernel ipynb fixtures (src/application/kernel/rust_fn_kernel.rs)",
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
