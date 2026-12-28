//! Data-driven suite for the jupyter-protocol domain, server side
//! (ADR 0004/0009): src/domain/server.rs — Channel/Header/Envelope/Message
//! shapes and the msg_type vocabulary at protocol 5.4.

use dyn_rt_jupyter_protocol::domain::{Channel, Envelope, Header, Message, PROTOCOL_VERSION, msg};
use dyn_rt_reflect::{EntityMap, box_reflect, entity_map};
use dyn_rt_test_support::{TestReport, new_test_title};

struct DomainCase {
    test_title: Option<String>,
    run: fn() -> String,
    expected: &'static str,
}

macro_rules! domain_case {
    ($run:expr, $expected:expr $(, test_title = $title:expr)?) => {
        DomainCase {
            test_title: None $(.or(Some($title.to_string())))?,
            run: $run,
            expected: $expected,
        }
    };
}

fn header() -> Header {
    Header {
        msg_id: "m-1".to_string(),
        session: "s-1".to_string(),
        username: "tester".to_string(),
        date: "2026-01-01T00:00:00Z".to_string(),
        msg_type: msg::EXECUTE_REQUEST.to_string(),
        version: PROTOCOL_VERSION.to_string(),
    }
}

#[test]
fn domain_server_cases() {
    let test_data: Vec<DomainCase> = vec![
        domain_case!(
            || Channel::ALL
                .iter()
                .map(|c| c.as_str())
                .collect::<Vec<_>>()
                .join(","),
            "shell,iopub,stdin,control,heartbeat",
            test_title = "Channel::ALL wire names in order"
        ),
        domain_case!(
            || Channel::Control.as_str().to_string(),
            "control",
            test_title = "Channel::as_str"
        ),
        domain_case!(
            || {
                let h = header();
                format!("{}|{}|{}|{}", h.msg_id, h.session, h.msg_type, h.version)
            },
            "m-1|s-1|execute_request|5.4",
            test_title = "Header carries msg_id/session/msg_type/version 5.4"
        ),
        domain_case!(
            || {
                let envelope = Envelope {
                    header: header(),
                    parent_header: None,
                    metadata: EntityMap::new(),
                    content: box_reflect(entity_map! { "code" => "x".to_string() }),
                    buffers: vec![vec![1, 2, 3]],
                };
                let message = Message {
                    envelope,
                    channel: Channel::Shell,
                };
                format!(
                    "{}|{}|{}|{}",
                    message.channel.as_str(),
                    message.envelope.header.msg_type,
                    message.envelope.parent_header.is_none(),
                    message.envelope.buffers.len()
                )
            },
            "shell|execute_request|true|1",
            test_title = "Message = envelope + channel"
        ),
        domain_case!(
            || format!("{}|{}", msg::KERNEL_INFO_REQUEST, msg::EXECUTE_REPLY),
            "kernel_info_request|execute_reply",
            test_title = "msg vocabulary spot check"
        ),
    ];
    let mut report = TestReport::new(
        "domain_server_cases",
        "jupyter-protocol domain server: wire types + msg vocabulary (src/domain/server.rs)",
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
