//! Data-driven suite for src/domain/path.rs (ADR 0004/0009): Path tree renderer.

use dyn_rt_test_support::{TestReport, new_test_title};
use dyn_rt_uri::domain::Path;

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
fn path_render_cases() {
    let test_data: Vec<Case> = vec![
        case!(
            || Path::Abempty(vec!["a".to_string(), "b".to_string()]).to_uri_string(),
            "/a/b",
            test_title = "Path::Abempty renders leading-slash segments"
        ),
        case!(
            || Path::Abempty(Vec::new()).to_uri_string(),
            "",
            test_title = "Path::Abempty([]) renders empty"
        ),
        case!(
            || Path::Absolute(vec!["a".to_string()]).to_uri_string(),
            "/a",
            test_title = "Path::Absolute renders with leading slash"
        ),
        case!(
            || Path::Absolute(Vec::new()).to_uri_string(),
            "/",
            test_title = "Path::Absolute([]) renders '/'"
        ),
        case!(
            || Path::Rootless(vec!["ada@example.com".to_string()]).to_uri_string(),
            "ada@example.com",
            test_title = "Path::Rootless renders without leading slash (mailto-style)"
        ),
        case!(
            || Path::Noscheme(vec!["a".to_string(), "b:c".to_string()]).to_uri_string(),
            "a/b:c",
            test_title = "Path::Noscheme renders like rootless (':' allowed in later segments)"
        ),
        case!(
            || Path::Empty.to_uri_string(),
            "",
            test_title = "Path::Empty renders empty"
        ),
    ];
    let mut report = TestReport::new(
        "path_render_cases",
        "uri domain path: Path::to_uri_string renderer (src/domain/path.rs)",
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
