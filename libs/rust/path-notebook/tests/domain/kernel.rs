//! Cases for `src/domain/kernel.rs`: `reference_request` — the reference →
//! `execute_request` frame mapping the kernel answers (fn → `metadata.dynrt
//! {fn, args}`, cell → `content.cell_id`).

use dyn_rt_jupyter_notebook_runtime::domain::wire::*;
use dyn_rt_path_notebook::domain::kernel::reference_request;
use dyn_rt_path_notebook::domain::reference::{
    PathNotebookError, REF_ARGS, REF_CELL, REF_FN, REF_NOTEBOOK, REFERENCE_SCHEME, SCHEME_CELL,
    SCHEME_FN,
};
use dyn_rt_reflect::{EntityMap, entity_map};
use dyn_rt_test_support::{TestReport, new_test_title};

struct Case {
    test_title: Option<String>,
    check: fn() -> Option<String>,
}

#[test]
fn reference_request_cases() {
    let test_data: Vec<Case> = vec![
        Case {
            test_title: Some(
                "fn reference → execute_request on shell with metadata.dynrt {fn, args} and content.code = slug"
                    .to_string(),
            ),
            check: || {
                let reference = entity_map! {
                    REFERENCE_SCHEME => SCHEME_FN.to_string(),
                    REF_FN => "to_cents".to_string(),
                    REF_ARGS => entity_map! { "value" => 1i64 },
                };
                let msg = reference_request(&reference, None, "sess-1").ok()?;
                if msg.header.msg_type != MSG_EXECUTE_REQUEST
                    || msg.channel != JupyterChannel::Shell
                    || msg.header.session != "sess-1"
                {
                    return Some(format!(
                        "header = {} {} {}",
                        msg.header.msg_type, msg.header.session, msg.channel.as_str()
                    ));
                }
                if msg.content.get_str(CONTENT_CODE) != Some("to_cents") {
                    return Some("content.code mismatch".to_string());
                }
                let dynrt = msg
                    .metadata
                    .get(DYNRT_METADATA)?
                    .reflect_as_any()
                    .downcast_ref::<EntityMap>()?;
                if dynrt.get_str(DYNRT_FN) != Some("to_cents") {
                    return Some("dynrt.fn mismatch".to_string());
                }
                let args = dynrt
                    .get(DYNRT_ARGS)?
                    .reflect_as_any()
                    .downcast_ref::<EntityMap>()?;
                if args.get_i64("value") != Some(1) {
                    return Some("dynrt.args mismatch".to_string());
                }
                None
            },
        },
        Case {
            test_title: Some(
                "call-time args merge OVER the reference's own args (reference args first)"
                    .to_string(),
            ),
            check: || {
                let reference = entity_map! {
                    REFERENCE_SCHEME => SCHEME_FN.to_string(),
                    REF_FN => "f".to_string(),
                    REF_ARGS => entity_map! { "a" => 1i64, "b" => 2i64 },
                };
                let call_args = entity_map! { "b" => 9i64, "c" => 3i64 };
                let msg = reference_request(&reference, Some(&call_args), "s").ok()?;
                let dynrt = msg
                    .metadata
                    .get(DYNRT_METADATA)?
                    .reflect_as_any()
                    .downcast_ref::<EntityMap>()?;
                let args = dynrt
                    .get(DYNRT_ARGS)?
                    .reflect_as_any()
                    .downcast_ref::<EntityMap>()?;
                if args.get_i64("a") != Some(1)
                    || args.get_i64("b") != Some(9)
                    || args.get_i64("c") != Some(3)
                {
                    return Some("args merge mismatch".to_string());
                }
                None
            },
        },
        Case {
            test_title: Some(
                "cell reference → content.cell_id (+ code) set, no metadata.dynrt".to_string(),
            ),
            check: || {
                let reference = entity_map! {
                    REFERENCE_SCHEME => SCHEME_CELL.to_string(),
                    REF_NOTEBOOK => "hooks.ipynb".to_string(),
                    REF_CELL => "hook-1".to_string(),
                };
                let msg = reference_request(&reference, None, "s").ok()?;
                if msg.content.get_str(CONTENT_CELL_ID) != Some("hook-1")
                    || msg.content.get_str(CONTENT_CODE) != Some("hook-1")
                {
                    return Some("cell_id/code mismatch".to_string());
                }
                if msg.metadata.contains_key(DYNRT_METADATA) {
                    return Some("cell refs must not carry metadata.dynrt".to_string());
                }
                None
            },
        },
        Case {
            test_title: Some("unknown scheme → UnsupportedScheme".to_string()),
            check: || {
                let reference = entity_map! {
                    REFERENCE_SCHEME => "uri".to_string(),
                    "uri" => "s3://x".to_string(),
                };
                match reference_request(&reference, None, "s") {
                    Err(PathNotebookError::UnsupportedScheme(s)) if s == "uri" => None,
                    other => Some(format!("got {other:?}")),
                }
            },
        },
        Case {
            test_title: Some("fn reference without a slug → UnsupportedScheme".to_string()),
            check: || {
                let reference = entity_map! { REFERENCE_SCHEME => SCHEME_FN.to_string() };
                match reference_request(&reference, None, "s") {
                    Err(PathNotebookError::UnsupportedScheme(_)) => None,
                    other => Some(format!("got {other:?}")),
                }
            },
        },
    ];
    let mut report = TestReport::new(
        "reference_request_cases",
        "reference → execute_request frame mapping (src/domain/kernel.rs)",
    );
    for case in &test_data {
        let title = new_test_title!(case.test_title);
        report.begin_case(title.clone());
        match (case.check)() {
            None => report.pass(title.clone()),
            Some(reason) => report.fail_case(reason),
        }
    }
    report.finish();
}
