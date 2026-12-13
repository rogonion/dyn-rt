// Reflect values are not Send/Sync — fine for the single-threaded in-process runtime.
#![allow(clippy::arc_with_non_send_sync)]

//! Data-driven suite for src/application.rs (ADR 0004/0009): walk_paths
//! (root / explicit paths / leaves-only) and verdict_of (bool verdicts, error
//! broadcasts, bad verdicts).

#[path = "common/mod.rs"]
mod common;

use dyn_rt_reflect::box_reflect;
use dyn_rt_test_support::{TestReport, new_test_title};
use dyn_rt_validator::application::{OutcomeSummary, verdict_of, walk_paths};
use dyn_rt_validator::domain::WalkConfig;
use dyn_rt_validator::error::ValidatorError;

use crate::common::nested_doc;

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

#[test]
fn application_cases() {
    let test_data: Vec<Case> = vec![
        case!(
            || walk_paths(&nested_doc(), &WalkConfig::default()).join(","),
            "$.a,$.b.c,$.b.d[0],$.b.d[1]",
            test_title = "walk_paths default: leaves only, root $"
        ),
        case!(
            || {
                let config = WalkConfig {
                    leaves_only: false,
                    ..WalkConfig::default()
                };
                walk_paths(&nested_doc(), &config).join(",")
            },
            "$,$.a,$.b,$.b.c,$.b.d,$.b.d[0],$.b.d[1]",
            test_title = "walk_paths leaves_only=false: containers included, root first"
        ),
        case!(
            || {
                let config = WalkConfig {
                    root: Some("$.b".to_string()),
                    ..WalkConfig::default()
                };
                walk_paths(&nested_doc(), &config).join(",")
            },
            "$.b.c,$.b.d[0],$.b.d[1]",
            test_title = "walk_paths with root $.b: walk starts under the root"
        ),
        case!(
            || {
                let config = WalkConfig {
                    paths: Some(vec!["$.a".to_string(), "$.b.c".to_string()]),
                    ..WalkConfig::default()
                };
                walk_paths(&nested_doc(), &config).join(",")
            },
            "$.a,$.b.c",
            test_title = "walk_paths with explicit paths: returned verbatim"
        ),
        case!(
            || {
                let summary = OutcomeSummary {
                    status: "ok".to_string(),
                    results: vec!["true".to_string()],
                    error: None,
                };
                format!("{:?}", verdict_of("$.a", &summary).unwrap())
            },
            "Pass",
            test_title = "verdict_of: execute_result true -> Pass"
        ),
        case!(
            || {
                let summary = OutcomeSummary {
                    status: "ok".to_string(),
                    results: vec!["false".to_string()],
                    error: None,
                };
                format!("{:?}", verdict_of("$.a", &summary).unwrap())
            },
            "Fail(\"validator returned false\")",
            test_title = "verdict_of: execute_result false -> Fail"
        ),
        case!(
            || {
                let summary = OutcomeSummary {
                    status: "error".to_string(),
                    results: vec![],
                    error: Some("fn 'x' failed: boom".to_string()),
                };
                format!("{:?}", verdict_of("$.a", &summary).unwrap())
            },
            "Fail(\"fn 'x' failed: boom\")",
            test_title = "verdict_of: error broadcast -> Fail with the error text"
        ),
        case!(
            || {
                let summary = OutcomeSummary {
                    status: "ok".to_string(),
                    results: vec!["{a:1}".to_string()],
                    error: None,
                };
                match verdict_of("$.a", &summary) {
                    Err(ValidatorError::BadVerdict { path, .. }) => format!("BadVerdict:{path}"),
                    other => format!("unexpected: {other:?}"),
                }
            },
            "BadVerdict:$.a",
            test_title = "verdict_of: non-bool result -> BadVerdict"
        ),
        case!(
            || {
                let summary = OutcomeSummary {
                    status: "ok".to_string(),
                    results: vec![],
                    error: None,
                };
                match verdict_of("$.a", &summary) {
                    Err(ValidatorError::BadVerdict { .. }) => "BadVerdict".to_string(),
                    other => format!("unexpected: {other:?}"),
                }
            },
            "BadVerdict",
            test_title = "verdict_of: no execute_result -> BadVerdict"
        ),
        case!(
            || box_reflect(1i64).reflect_type_name().to_string(),
            "i64",
            test_title = "sanity: scalar type name used by type_key_of"
        ),
    ];
    let mut report = TestReport::new(
        "validator_application_cases",
        "validator application: walk_paths + verdict_of (src/application.rs)",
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
