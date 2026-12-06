//! Data-driven suite for src/application/kernel/super_kernel.rs (ADR 0004/0009):
//! the SuperKernel KernelBackend — directive dispatch, protocol broadcasts,
//! execution counting, silent mode, shutdown/interrupt.

use dyn_rt_jupyter_protocol::application::{execute_request, kernel_info_request};
use dyn_rt_jupyter_protocol::domain::msg;
use dyn_rt_jupyter_server::domain::server::{ExecutionContext, KernelBackend};
use dyn_rt_super_kernel::application::kernel::SuperKernel;
use dyn_rt_test_support::{TestReport, new_test_title};

use crate::common::{
    EchoHandler, FailHandler, PlainHandler, content_bool, content_i64, content_str,
    execute_request_flags, kind_of, request_of,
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

fn echo_kernel() -> SuperKernel {
    let mut kernel = SuperKernel::new();
    kernel.register_handler(Box::new(EchoHandler));
    kernel
}

/// Summarizes a KernelReply: `reply_kind|status|count|broadcast_kinds`.
fn summarize(reply: &dyn_rt_jupyter_server::domain::server::KernelReply) -> String {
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

#[test]
fn super_kernel_cases() {
    let test_data: Vec<Case> = vec![
        case!(
            || {
                let kernel = echo_kernel();
                let info = kernel.info();
                format!(
                    "{}|{}|{}|{}|{}",
                    info.implementation,
                    info.language_info.name,
                    info.language_info.mimetype,
                    info.language_info.file_extension,
                    info.protocol_version
                )
            },
            "dyn-rt-super-kernel|markdown|text/markdown|.md|5.4",
            test_title = "info reports the markdown super-kernel"
        ),
        case!(
            || {
                let mut kernel = echo_kernel();
                let request = execute_request_flags(
                    "<!-- dynrt:kernel echo -->\n<!-- dynrt:echo hi there -->\n",
                    "cell-1",
                    false,
                );
                let reply = kernel
                    .handle(&request, &ExecutionContext::default())
                    .unwrap();
                let summary = summarize(&reply);
                let stream_text = content_str(&reply.broadcasts[0], "text");
                let result = content_i64(&reply.broadcasts[1], "execution_count");
                format!("{summary}|{stream_text}|{result}")
            },
            "shell:execute_reply|ok|1|iopub:stream,iopub:execute_result|hi there\n|1",
            test_title = "execute dispatches on dynrt:kernel to the handler: stream + execute_result + ok reply"
        ),
        case!(
            || {
                let mut kernel = echo_kernel();
                let ctx = ExecutionContext::default();
                let first = execute_request_flags("<!-- dynrt:kernel echo -->\n", "c1", false);
                let second = execute_request_flags("<!-- dynrt:kernel echo -->\n", "c2", false);
                kernel.handle(&first, &ctx).unwrap();
                let reply = kernel.handle(&second, &ctx).unwrap();
                format!(
                    "{}|{}",
                    content_i64(reply.reply.as_ref().unwrap(), "execution_count"),
                    kernel.execution_count()
                )
            },
            "2|2",
            test_title = "execution_count increments per execute_request"
        ),
        case!(
            || {
                let mut kernel = echo_kernel();
                let request =
                    execute_request_flags("<!-- dynrt:kernel nope -->\n", "cell-1", false);
                let reply = kernel
                    .handle(&request, &ExecutionContext::default())
                    .unwrap();
                let summary = summarize(&reply);
                let ename = content_str(&reply.broadcasts[0], "ename");
                format!("{summary}|{ename}")
            },
            "shell:execute_reply|error|1|iopub:error|HandlerError",
            test_title = "unknown dynrt:kernel with no default handler: in-band error broadcast + error reply"
        ),
        case!(
            || {
                let mut kernel = SuperKernel::new();
                kernel.register_handler(Box::new(FailHandler));
                let request =
                    execute_request_flags("<!-- dynrt:kernel fail -->\n", "cell-1", false);
                let reply = kernel
                    .handle(&request, &ExecutionContext::default())
                    .unwrap();
                let summary = summarize(&reply);
                let ename = content_str(&reply.broadcasts[0], "ename");
                let evalue = content_str(&reply.broadcasts[0], "evalue");
                format!("{summary}|{ename}|{evalue}")
            },
            "shell:execute_reply|error|1|iopub:error|Boom|fail handler exploded",
            test_title =
                "failing handler: error broadcast carries ename/evalue, reply status error"
        ),
        case!(
            || {
                let mut kernel = SuperKernel::new();
                kernel.set_default_handler(Box::new(PlainHandler));
                let request = execute_request("# just markdown\n", "cell-9", "s", "u");
                let reply = kernel
                    .handle(&request, &ExecutionContext::default())
                    .unwrap();
                let summary = summarize(&reply);
                let text = content_str(&reply.broadcasts[0], "text");
                format!("{summary}|{text}")
            },
            "shell:execute_reply|ok|1|iopub:stream|plain: cell-9",
            test_title =
                "no dynrt:kernel directive falls back to the default handler (which sees cell_id)"
        ),
        case!(
            || {
                let mut kernel = echo_kernel();
                let request = execute_request_flags("<!-- dynrt:kernel echo -->\n", "cell-1", true);
                let reply = kernel
                    .handle(&request, &ExecutionContext::default())
                    .unwrap();
                let summary = summarize(&reply);
                format!("{summary}|{}", kernel.execution_count())
            },
            "shell:execute_reply|ok|1||1",
            test_title = "silent=true suppresses broadcasts but still counts and replies"
        ),
        case!(
            || {
                let mut kernel = echo_kernel();
                let request = request_of(
                    msg::SHUTDOWN_REQUEST,
                    dyn_rt_reflect::entity_map! { "restart" => true },
                );
                let reply = kernel
                    .handle(&request, &ExecutionContext::default())
                    .unwrap();
                let reply = reply.reply.as_ref().unwrap();
                format!(
                    "{}|{}|{:?}",
                    kind_of(reply),
                    content_bool(reply, "restart"),
                    kernel.shutdowns()
                )
            },
            "shell:shutdown_reply|true|[true]",
            test_title = "shutdown_request replies shutdown_reply with the restart flag"
        ),
        case!(
            || {
                let mut kernel = echo_kernel();
                let request = request_of(msg::INTERRUPT_REQUEST, dyn_rt_reflect::EntityMap::new());
                let reply = kernel
                    .handle(&request, &ExecutionContext::default())
                    .unwrap();
                let interrupted = kernel.interrupted();
                let request = execute_request_flags("<!-- dynrt:kernel echo -->\n", "c", false);
                kernel
                    .handle(&request, &ExecutionContext::default())
                    .unwrap();
                format!(
                    "{}|{}|{}",
                    kind_of(reply.reply.as_ref().unwrap()),
                    interrupted,
                    kernel.interrupted()
                )
            },
            "shell:interrupt_reply|true|false",
            test_title = "interrupt_request sets the flag; the next execution clears it"
        ),
        case!(
            || {
                let mut kernel = echo_kernel();
                let request = kernel_info_request("s", "u");
                kernel
                    .handle(&request, &ExecutionContext::default())
                    .err()
                    .map(|e| e.to_string())
                    .unwrap_or_else(|| "no error".to_string())
            },
            "invalid request: super-kernel does not handle msg_type: kernel_info_request",
            test_title =
                "kernel_info_request is rejected by handle (the server answers it from info())"
        ),
    ];
    let mut report = TestReport::new(
        "super_kernel_cases",
        "super-kernel application super_kernel: SuperKernel KernelBackend dispatch (src/application/kernel/super_kernel.rs)",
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
