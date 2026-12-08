//! Data-driven suite for src/application.rs (ADR 0004/0009). The URI-string
//! cases live in the SHARED conformance table `libs/testdata/uri/cases.json`
//! (input string + canonical render + parsed tree as JSON + typed error), so
//! the TypeScript port can run the same table; this suite loads it and checks
//! parse / render / tree / error / round-trip per case in one loop. The
//! percent-decode / query-pairs helper suites stay in-code (they are not URI
//! documents).

#[path = "common/mod.rs"]
mod common;

use dyn_rt_test_support::{TestReport, new_test_title};
use dyn_rt_uri::application::{parse, percent_decode, percent_decode_str, query_pairs, render};
use dyn_rt_uri::domain::UriReference;

use common::conformance_cases;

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
fn shared_conformance_cases() {
    let mut report = TestReport::new(
        "shared_conformance_cases",
        "uri application: shared libs/testdata/uri/cases.json — parse/render/tree/error/round-trip per case (src/application.rs)",
    );
    for case in &conformance_cases() {
        let input = case["input"].as_str().expect("input");
        report.begin_case(new_test_title!(Some(format!("case {input:?}"))));
        let got = match parse(input) {
            Ok(tree) => {
                let rendered = render(&tree);
                let tree_json = serde_json::to_value(&tree).expect("tree json");
                let expected_render = case["render"].as_str().expect("render");
                let expected_tree = &case["tree"];
                let mut problems = Vec::new();
                if rendered != expected_render {
                    problems.push(format!(
                        "render: expected {expected_render:?}, got {rendered:?}"
                    ));
                }
                if &tree_json != expected_tree {
                    problems.push(format!(
                        "tree: expected {}, got {}",
                        serde_json::to_string(expected_tree).unwrap(),
                        serde_json::to_string(&tree_json).unwrap()
                    ));
                }
                // round-trip: parse(render(tree)) == tree
                match parse(&rendered) {
                    Ok(again) if again == tree => {}
                    Ok(again) => {
                        problems.push(format!("round-trip: reparse gave {}", render(&again)))
                    }
                    Err(err) => problems.push(format!("round-trip reparse failed: {err}")),
                }
                if problems.is_empty() {
                    format!("ok:{rendered}")
                } else {
                    problems.join("; ")
                }
            }
            Err(err) => {
                let expected_error = case["error"].as_str().expect("error");
                if err.to_string() == expected_error {
                    format!("err:{err}")
                } else {
                    format!("error: expected {expected_error:?}, got {err}")
                }
            }
        };
        let expected_prefix = if case.get("error").is_some() {
            "err:"
        } else {
            "ok:"
        };
        if !got.starts_with(expected_prefix) {
            report.fail_case(format!("expected {expected_prefix}..., got {got:?}"));
        }
    }
    report.finish();
}

#[test]
fn decode_and_query_cases() {
    let test_data: Vec<Case> = vec![
        case!(
            || percent_decode("a%20b%41")
                .map(|b| String::from_utf8(b).unwrap())
                .unwrap_or_default(),
            "a bA",
            test_title = "percent_decode: %20 space, %41 'A'"
        ),
        case!(
            || percent_decode_str("%2f%2F").unwrap_or_default(),
            "//",
            test_title = "percent_decode_str: %2f '/'"
        ),
        case!(
            || percent_decode("a%2")
                .err()
                .map(|e| e.to_string())
                .unwrap_or_default(),
            "invalid pct-encoded in percent-decode input: \"a%2\"",
            test_title = "percent_decode rejects bad pct"
        ),
        case!(
            || {
                let uri = match parse("dynrt://h/p?op=run&empty=&flag&x=%41").unwrap() {
                    UriReference::Absolute(u) => u,
                    _ => panic!("absolute"),
                };
                query_pairs(&uri)
                    .unwrap()
                    .unwrap()
                    .iter()
                    .map(|(k, v)| format!("{k}={v}"))
                    .collect::<Vec<_>>()
                    .join(";")
            },
            "op=run;empty=;flag=;x=A",
            test_title =
                "query_pairs: & split, first '=' split, pct-decoded, flag param has empty value"
        ),
        case!(
            || match parse("dynrt://h/p").unwrap() {
                UriReference::Absolute(u) => format!("{:?}", query_pairs(&u).unwrap()),
                _ => panic!("absolute"),
            },
            "None",
            test_title = "query_pairs of a URI without query is None"
        ),
    ];
    let mut report = TestReport::new(
        "decode_and_query_cases",
        "uri application: percent_decode / percent_decode_str / query_pairs (src/application.rs)",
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

#[test]
fn render_of_parsed_is_idempotent() {
    // render(parse(x)) twice must be a fixed point — over the shared table
    let mut report = TestReport::new(
        "render_of_parsed_is_idempotent",
        "uri application: render is idempotent on parsed trees, over the shared conformance table (src/application.rs)",
    );
    for case in &conformance_cases() {
        let input = case["input"].as_str().expect("input");
        if case.get("error").is_some() {
            continue;
        }
        report.begin_case(new_test_title!(Some(format!("idempotent {input:?}"))));
        let once = parse(input).map(|r| render(&r)).unwrap_or_default();
        let twice = parse(&once).map(|r| render(&r)).unwrap_or_default();
        if once != twice {
            report.fail_case(format!("expected idempotent, got {once:?} then {twice:?}"));
        }
    }
    report.finish();
}
