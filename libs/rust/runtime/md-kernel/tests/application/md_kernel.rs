//! Data-driven suite for src/application/kernel/md_kernel.rs (ADR 0004/0009):
//! the MdKernel KernelBackend — kernel-request routing (name / tags /
//! capabilities / default), config parsing, AST forwarding, protocol
//! broadcasts, execution counting, silent mode, shutdown/interrupt.

use dyn_rt_jupyter_protocol::application::{execute_request, kernel_info_request};
use dyn_rt_jupyter_protocol::domain::msg;
use dyn_rt_jupyter_server::domain::server::{ExecutionContext, KernelBackend};
use dyn_rt_md_kernel::application::kernel::MdKernel;
use dyn_rt_test_support::{TestReport, new_test_title};

use crate::common::{
    AstHandler, EchoHandler, FailHandler, PlainHandler, content_bool, content_i64, content_str,
    echo_cell_code, execute_request_flags, kind_of, request_of,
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

fn kernel_with(
    handlers: Vec<Box<dyn dyn_rt_md_kernel::domain::kernel::DirectiveHandler>>,
    default: bool,
) -> MdKernel {
    let mut kernel = MdKernel::new();
    for handler in handlers {
        kernel.register_handler(handler);
    }
    if default {
        kernel.set_default_handler(Box::new(PlainHandler));
    }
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

/// A kernel-request cell with the given config body.
fn config_cell(config: &str) -> String {
    format!(
        "<!--dynrt-directive-->\n<!--dynrt-kernel-request-->\n```toml dynrt.md-kernel.config\n{config}\n```\n<!--dynrt-kernel-request-->\n<!--dynrt-directive-->\n"
    )
}

#[test]
fn md_kernel_cases() {
    let test_data: Vec<Case> = vec![
        case!(
            || {
                let kernel = kernel_with(vec![Box::new(EchoHandler)], false);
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
            "dyn-rt-md-kernel|markdown|text/markdown|.md|5.4",
            test_title = "info reports the markdown kernel"
        ),
        case!(
            || {
                let mut kernel = kernel_with(vec![Box::new(EchoHandler)], false);
                let request = execute_request_flags(echo_cell_code(), "cell-1", false);
                let reply = kernel
                    .handle(&request, &ExecutionContext::default())
                    .unwrap();
                let summary = summarize(&reply);
                let stream_text = content_str(&reply.broadcasts[0], "text");
                format!("{summary}|{}", stream_text.trim_end())
            },
            "shell:execute_reply|ok|1|iopub:stream,iopub:execute_result|hello dyn-rt",
            test_title = "kernel request with name=echo routes to the echo handler: stream + execute_result + ok reply"
        ),
        case!(
            || {
                let mut kernel = kernel_with(vec![Box::new(EchoHandler)], false);
                let code = "<!--dynrt-directive-->\n<!--dynrt-kernel-request-->\n```toml dynrt.md-kernel.config\ntags = [\"demo\"]\n```\n<!--dynrt-kernel-request-->\n```toml dynrt.echo\nvia tags\n```\n<!--dynrt-directive-->\n".to_string();
                let request = execute_request_flags(&code, "cell-1", false);
                let reply = kernel
                    .handle(&request, &ExecutionContext::default())
                    .unwrap();
                let stream_text = content_str(&reply.broadcasts[0], "text");
                format!(
                    "{}|{}",
                    content_str(reply.reply.as_ref().unwrap(), "status"),
                    stream_text.trim_end()
                )
            },
            "ok|via tags",
            test_title = "routing by tags when no name is given"
        ),
        case!(
            || {
                let mut kernel = kernel_with(vec![Box::new(EchoHandler)], false);
                let request = execute_request_flags(
                    &config_cell("capabilities = [\"stream\"]\n"),
                    "cell-1",
                    false,
                );
                let reply = kernel
                    .handle(&request, &ExecutionContext::default())
                    .unwrap();
                content_str(reply.reply.as_ref().unwrap(), "status")
            },
            "ok",
            test_title = "routing by capabilities"
        ),
        case!(
            || {
                let mut kernel =
                    kernel_with(vec![Box::new(EchoHandler), Box::new(AstHandler)], false);
                // both claim nothing overlapping; name wins over tags
                let request = execute_request_flags(
                    &config_cell("name = \"ast\"\ntags = [\"demo\"]\n"),
                    "cell-1",
                    false,
                );
                let reply = kernel
                    .handle(&request, &ExecutionContext::default())
                    .unwrap();
                let stream_text = content_str(&reply.broadcasts[0], "text");
                stream_text.trim_end().to_string()
            },
            "code_blocks=1 dynrt_blocks=1",
            test_title = "exact name match wins over tags; handler receives the AST (counts the config block)"
        ),
        case!(
            || {
                let mut kernel = kernel_with(vec![Box::new(EchoHandler)], false);
                let request =
                    execute_request_flags(&config_cell("name = \"nope\"\n"), "cell-1", false);
                let reply = kernel
                    .handle(&request, &ExecutionContext::default())
                    .unwrap();
                let summary = summarize(&reply);
                let evalue = content_str(&reply.broadcasts[0], "evalue");
                format!("{summary}|{evalue}")
            },
            "shell:execute_reply|error|1|iopub:error|no directive handler registered for kernel: nope",
            test_title = "unknown name with no default handler: in-band error + error reply"
        ),
        case!(
            || {
                let mut kernel = kernel_with(vec![Box::new(EchoHandler)], true);
                let request =
                    execute_request("# plain markdown, no envelope\n", "cell-9", "s", "u");
                let reply = kernel
                    .handle(&request, &ExecutionContext::default())
                    .unwrap();
                let summary = summarize(&reply);
                let text = content_str(&reply.broadcasts[0], "text");
                format!("{summary}|{}", text.trim_end())
            },
            "shell:execute_reply|ok|1|iopub:stream|plain: cell-9",
            test_title = "cell without kernel request falls back to the default handler (which sees cell_id)"
        ),
        case!(
            || {
                let mut kernel = kernel_with(vec![Box::new(EchoHandler)], false);
                let request = execute_request_flags(&config_cell("= bad toml\n"), "cell-1", false);
                let reply = kernel
                    .handle(&request, &ExecutionContext::default())
                    .unwrap();
                let summary = summarize(&reply);
                let evalue = content_str(&reply.broadcasts[0], "evalue");
                let first_line = evalue.lines().next().unwrap_or("");
                format!("{summary}|{first_line}")
            },
            "shell:execute_reply|error|1|iopub:error|kernel config parse error (toml): deserialization failed: toml: TOML parse error at line 1, column 1",
            test_title = "invalid kernel config toml: ConfigParse surfaces as in-band error"
        ),
        case!(
            || {
                let mut kernel = kernel_with(vec![Box::new(FailHandler)], false);
                let request =
                    execute_request_flags(&config_cell("name = \"fail\"\n"), "cell-1", false);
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
                let mut kernel = kernel_with(vec![Box::new(EchoHandler)], false);
                let ctx = ExecutionContext::default();
                let first = execute_request_flags(echo_cell_code(), "c1", false);
                let second = execute_request_flags(echo_cell_code(), "c2", false);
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
                let mut kernel = kernel_with(vec![Box::new(EchoHandler)], false);
                let request = execute_request_flags(echo_cell_code(), "cell-1", true);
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
                let mut kernel = kernel_with(vec![Box::new(EchoHandler)], false);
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
                let mut kernel = kernel_with(vec![Box::new(EchoHandler)], false);
                let request = request_of(msg::INTERRUPT_REQUEST, dyn_rt_reflect::EntityMap::new());
                let reply = kernel
                    .handle(&request, &ExecutionContext::default())
                    .unwrap();
                let interrupted = kernel.interrupted();
                let request = execute_request_flags(echo_cell_code(), "c", false);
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
                let mut kernel = kernel_with(vec![Box::new(EchoHandler)], false);
                let request = kernel_info_request("s", "u");
                kernel
                    .handle(&request, &ExecutionContext::default())
                    .err()
                    .map(|e| e.to_string())
                    .unwrap_or_else(|| "no error".to_string())
            },
            "invalid request: md-kernel does not handle msg_type: kernel_info_request",
            test_title =
                "kernel_info_request is rejected by handle (the server answers it from info())"
        ),
    ];
    let mut report = TestReport::new(
        "md_kernel_cases",
        "md-kernel application md_kernel: MdKernel KernelBackend routing/dispatch (src/application/kernel/md_kernel.rs)",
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
