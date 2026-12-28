//! Data-driven suite for src/application/server/dispatch.rs (ADR 0004/0009):
//! status/reply envelope builders and execute_request content parsing.

use crate::common::{execute_request, kernel_info_request};
use dyn_rt_jupyter_protocol::domain::msg;
use dyn_rt_jupyter_server::adapters::server::{
    execute_request_of, kernel_info_reply, status_message,
};
use dyn_rt_jupyter_server::domain::server::KernelInfo;
use std::future::Future;
use std::pin::Pin;

use dyn_rt_test_support::{TestReport, new_test_title};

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

fn stub_info() -> KernelInfo {
    use dyn_rt_jupyter_server::domain::server::LanguageInfo;
    KernelInfo {
        protocol_version: "5.4".to_string(),
        implementation: "stub".to_string(),
        language_info: LanguageInfo {
            name: "stub".to_string(),
            version: "0.1".to_string(),
            mimetype: "text/plain".to_string(),
            file_extension: ".stub".to_string(),
        },
        banner: "b".to_string(),
    }
}

#[tokio::test]
async fn dispatch_cases() {
    let test_data: Vec<Case> = vec![
        case!(
            async {
                let req = execute_request("# code", "cell-1");
                let status = status_message(&req, "busy");
                format!(
                    "{}|{}|{}",
                    status.channel.as_str(),
                    status.envelope.header.msg_type,
                    status
                        .envelope
                        .parent_header
                        .as_ref()
                        .map(|h| h.msg_id == req.envelope.header.msg_id)
                        .unwrap_or(false)
                )
            },
            "iopub|status|true",
            test_title = "status_message: iopub status parented to the request"
        ),
        case!(
            async {
                let req = kernel_info_request();
                let reply = kernel_info_reply(&req, &stub_info());
                let content = reply.envelope.content.reflect_stable_string();
                format!(
                    "{}|{}|{}",
                    reply.channel.as_str(),
                    reply.envelope.header.msg_type,
                    content.contains("stub-kernel") || content.contains("stub")
                )
            },
            "shell|kernel_info_reply|true",
            test_title = "kernel_info_reply: shell reply with kernel info content"
        ),
        case!(
            async {
                let req = execute_request("# run\n", "code-0002");
                let parsed = execute_request_of(&req).unwrap();
                format!(
                    "{}|{}|{}",
                    parsed.code.trim(),
                    parsed.cell_id.as_deref().unwrap(),
                    parsed.store_history
                )
            },
            "# run|code-0002|true",
            test_title = "execute_request_of parses code + cell_id + flags"
        ),
        case!(
            async {
                let mut req = execute_request("# run", "c1");
                req.envelope.content = dyn_rt_reflect::box_reflect(42i64);
                execute_request_of(&req).unwrap_err().to_string()
            },
            "invalid request: execute_request content is not a map",
            test_title = "execute_request_of rejects non-map content"
        ),
        case!(
            async { msg::EXECUTE_REQUEST.to_string() },
            "execute_request",
            test_title = "msg type constant sanity"
        ),
    ];
    let mut report = TestReport::new(
        "dispatch_cases",
        "jupyter-server application dispatch: envelopes + execute_request parsing (src/application/server/dispatch.rs)",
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
