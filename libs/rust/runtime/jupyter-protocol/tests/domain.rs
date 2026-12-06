//! Data-driven suite for the jupyter-protocol DOMAIN (ADR 0004/0009):
//! src/domain.rs — channel/header/envelope/message shapes, the msg_type
//! vocabulary, and the Notebook (nbformat) accessors over a pure-JSON
//! EntityMap tree.

mod common;

use common::{code_cell, sample_notebook};
use dyn_rt_jupyter_protocol::domain::{
    Channel, Envelope, Header, Message, Notebook, PROTOCOL_VERSION, msg, nb,
};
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
fn domain_cases() {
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
        domain_case!(
            || {
                let notebook = sample_notebook();
                format!(
                    "{}|{}|{}|{}",
                    notebook.nbformat().unwrap(),
                    notebook.nbformat_minor().unwrap(),
                    notebook.cell_count(),
                    notebook
                        .cell(1)
                        .and_then(|c| c.get_str(nb::CELL_TYPE))
                        .unwrap()
                )
            },
            "4|5|2|code",
            test_title = "Notebook accessors: nbformat/minor/cells/cell type"
        ),
        domain_case!(
            || {
                let notebook = sample_notebook();
                let kernelspec = notebook
                    .metadata()
                    .and_then(|m| m.get("kernelspec"))
                    .and_then(|k| k.reflect_as_any().downcast_ref::<EntityMap>())
                    .and_then(|k| k.get_str("name"))
                    .unwrap()
                    .to_string();
                let first_cell_id = notebook
                    .cell(0)
                    .and_then(|c| c.get_str(nb::CELL_ID))
                    .unwrap();
                format!("{kernelspec}|{first_cell_id}")
            },
            "dynrt|md-1",
            test_title = "Notebook metadata + cell id traversal"
        ),
        domain_case!(
            || {
                let empty = Notebook::from_map(EntityMap::new());
                format!("{}|{}", empty.nbformat().is_none(), empty.cell_count())
            },
            "true|0",
            test_title = "empty Notebook: absent nbformat, zero cells"
        ),
        domain_case!(
            || {
                let cell = code_cell("c-9", "src");
                format!(
                    "{}|{}",
                    cell.get_str(nb::CELL_ID).unwrap(),
                    cell.get(nb::OUTPUTS).is_some()
                )
            },
            "c-9|true",
            test_title = "code cell map carries id and outputs"
        ),
    ];
    let mut report = TestReport::new(
        "domain_cases",
        "jupyter-protocol domain: wire types + nbformat Notebook accessors (src/domain.rs)",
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
