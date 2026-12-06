//! Data-driven suite for the jupyter-protocol APPLICATION (ADR 0004/0009):
//! src/application.rs — notebook validation, execute_request parsing
//! (code + cell_id + flags only), envelope reply construction, the unsigned
//! default signer, and id/date helpers.

mod common;

use common::{code_cell, full_execute_content, sample_notebook};
use dyn_rt_jupyter_protocol::application::{
    UnsignedSigner, new_header, parse_execute_request, reply_envelope, system_date_iso8601,
    validate_notebook,
};
use dyn_rt_jupyter_protocol::domain::{Envelope, EnvelopeSigner, JsonSeq, Notebook, msg, nb};
use dyn_rt_reflect::{EntityMap, box_reflect, entity_map};
use dyn_rt_test_support::{TestReport, new_test_title};

struct AppCase {
    test_title: Option<String>,
    run: fn() -> String,
    expected: &'static str,
}

macro_rules! app_case {
    ($run:expr, $expected:expr $(, test_title = $title:expr)?) => {
        AppCase {
            test_title: None $(.or(Some($title.to_string())))?,
            run: $run,
            expected: $expected,
        }
    };
}

fn request_envelope() -> Envelope {
    Envelope {
        header: new_header(msg::EXECUTE_REQUEST, "session-1", "tester"),
        parent_header: None,
        metadata: EntityMap::new(),
        content: box_reflect(full_execute_content()),
        buffers: Vec::new(),
    }
}

#[test]
fn application_cases() {
    let test_data: Vec<AppCase> = vec![
        app_case!(
            || validate_notebook(&sample_notebook())
                .map(|_| "ok".to_string())
                .unwrap_or_else(|e| e.to_string()),
            "ok",
            test_title = "validate: sample notebook is valid nbformat v4"
        ),
        app_case!(
            || {
                // rebuilt with nbformat 3
                let bad = Notebook::from_map(entity_map! {
                    nb::NBFORMAT => 3i64,
                    nb::NBFORMAT_MINOR => 5i64,
                    nb::CELLS => JsonSeq::new(),
                });
                validate_notebook(&bad).unwrap_err().to_string()
            },
            "invalid notebook document: \"nbformat\" must be 4, got Some(3)",
            test_title = "validate: nbformat != 4 rejected"
        ),
        app_case!(
            || {
                let bad = Notebook::from_map(entity_map! {
                    nb::NBFORMAT => 4i64,
                    nb::NBFORMAT_MINOR => 5i64,
                });
                validate_notebook(&bad).unwrap_err().to_string()
            },
            "invalid notebook document: missing \"cells\" sequence",
            test_title = "validate: missing cells rejected"
        ),
        app_case!(
            || {
                let bad_cell = entity_map! {
                    nb::CELL_ID => "x".to_string(),
                    nb::CELL_TYPE => "video".to_string(),
                    nb::METADATA => EntityMap::new(),
                };
                let bad = Notebook::from_map(entity_map! {
                    nb::NBFORMAT => 4i64,
                    nb::NBFORMAT_MINOR => 5i64,
                    nb::CELLS => vec![box_reflect(bad_cell)],
                });
                validate_notebook(&bad).unwrap_err().to_string()
            },
            "invalid notebook document: cells[0] has unknown cell_type \"video\"",
            test_title = "validate: unknown cell_type rejected"
        ),
        app_case!(
            || {
                let mut no_outputs = code_cell("c-1", "x");
                no_outputs.remove(nb::OUTPUTS);
                let bad = Notebook::from_map(entity_map! {
                    nb::NBFORMAT => 4i64,
                    nb::NBFORMAT_MINOR => 5i64,
                    nb::CELLS => vec![box_reflect(no_outputs)],
                });
                validate_notebook(&bad).unwrap_err().to_string()
            },
            "invalid notebook document: code cells[0] is missing \"outputs\"",
            test_title = "validate: code cell without outputs rejected"
        ),
        app_case!(
            || {
                let req = parse_execute_request(&full_execute_content()).unwrap();
                format!(
                    "{}|{}|{}|{}|{}|{}|{}",
                    req.code.trim(),
                    req.cell_id.as_deref().unwrap(),
                    req.silent,
                    req.store_history,
                    req.allow_stdin,
                    req.stop_on_error,
                    req.user_expressions.get_i64("x").unwrap()
                )
            },
            "# run|code-1|false|true|false|true|1",
            test_title = "execute_request: full content parses to code + cell_id + flags"
        ),
        app_case!(
            || {
                let minimal = entity_map! { "code" => "print(1)".to_string() };
                let req = parse_execute_request(&minimal).unwrap();
                format!(
                    "{}|{}|{}|{}|{}|{}",
                    req.code,
                    req.cell_id.is_none(),
                    req.silent,
                    req.store_history,
                    req.allow_stdin,
                    req.stop_on_error
                )
            },
            "print(1)|true|false|true|true|true",
            test_title = "execute_request: code-only content gets protocol defaults, no cell_id"
        ),
        app_case!(
            || parse_execute_request(&EntityMap::new())
                .unwrap_err()
                .to_string(),
            "invalid envelope: execute_request content is missing the \"code\" string",
            test_title = "execute_request: missing code is an error"
        ),
        app_case!(
            || {
                let parent = request_envelope();
                let parent_id = parent.header.msg_id.clone();
                let reply =
                    reply_envelope(&parent, msg::EXECUTE_REPLY, box_reflect(EntityMap::new()));
                format!(
                    "{}|{}|{}|{}|{}",
                    reply.header.msg_type,
                    reply.header.session,
                    reply
                        .parent_header
                        .as_ref()
                        .map(|h| h.msg_id == parent_id)
                        .unwrap_or(false),
                    reply.header.msg_id != parent_id,
                    reply.header.version
                )
            },
            "execute_reply|session-1|true|true|5.4",
            test_title = "reply_envelope: same session, parent header linked, fresh msg id"
        ),
        app_case!(
            || {
                let signer = UnsignedSigner;
                let sig = signer.signature(&[b"a", b"b"]);
                format!("{}|{}", sig.is_empty(), signer.verify(&[b"a"], &sig))
            },
            "true|true",
            test_title = "UnsignedSigner: empty signature, verify always true"
        ),
        app_case!(
            || {
                let date = system_date_iso8601();
                // ISO 8601 UTC shape: YYYY-MM-DDTHH:MM:SSZ
                let bytes = date.as_bytes();
                let shape_ok = date.len() == 20
                    && bytes[4] == b'-'
                    && bytes[7] == b'-'
                    && bytes[10] == b'T'
                    && bytes[13] == b':'
                    && bytes[16] == b':'
                    && bytes[19] == b'Z';
                format!("{shape_ok}|len={}", date.len())
            },
            "true|len=20",
            test_title = "system_date_iso8601: RFC 3339 UTC shape"
        ),
    ];
    let mut report = TestReport::new(
        "application_cases",
        "jupyter-protocol application: validate/execute_request/envelope/signer (src/application.rs)",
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
