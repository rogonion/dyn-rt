//! Cases for `src/domain/reference.rs`: the shared reference vocabulary keys
//! and the `PathNotebookError` enum (Display + source chaining).

use dyn_rt_path_notebook::domain::reference::{
    PathNotebookError, REF_ARGS, REF_CELL, REF_FN, REF_NOTEBOOK, REFERENCE_SCHEME, SCHEME_CELL,
    SCHEME_FN,
};
use dyn_rt_test_support::{TestReport, new_test_title};

struct KeyCase {
    test_title: Option<String>,
    actual: &'static str,
    expected: &'static str,
}

#[test]
fn key_registry_cases() {
    let test_data = vec![
        KeyCase {
            test_title: Some("reference scheme key is \"scheme\"".to_string()),
            actual: REFERENCE_SCHEME,
            expected: "scheme",
        },
        KeyCase {
            test_title: Some("fn scheme is \"fn\"".to_string()),
            actual: SCHEME_FN,
            expected: "fn",
        },
        KeyCase {
            test_title: Some("fn slug prop is \"fn\"".to_string()),
            actual: REF_FN,
            expected: "fn",
        },
        KeyCase {
            test_title: Some("args prop is \"args\"".to_string()),
            actual: REF_ARGS,
            expected: "args",
        },
        KeyCase {
            test_title: Some(
                "cell scheme is \"cell\" (not a reserved keyword in any language)".to_string(),
            ),
            actual: SCHEME_CELL,
            expected: "cell",
        },
        KeyCase {
            test_title: Some("cell id prop is \"cell\"".to_string()),
            actual: REF_CELL,
            expected: "cell",
        },
        KeyCase {
            test_title: None,
            actual: REF_NOTEBOOK,
            expected: "notebook",
        },
    ];
    let mut report = TestReport::new(
        "key_registry_cases",
        "reference vocabulary keys (src/domain/reference.rs)",
    );
    for case in &test_data {
        let title = new_test_title!(case.test_title);
        report.begin_case(title.clone());
        if case.actual != case.expected {
            report.fail_case(format!(
                "expected {:?}, got {:?}",
                case.expected, case.actual
            ));
        } else {
            report.pass(title.clone());
        }
    }
    report.finish();
}

#[test]
fn error_display_covers_all_variants() {
    let cases: Vec<(PathNotebookError, &str)> = vec![
        (
            PathNotebookError::NotFound("$.a".into()),
            "reference not found: $.a",
        ),
        (
            PathNotebookError::UnsupportedScheme("uri".into()),
            "unsupported reference scheme: \"uri\"",
        ),
        (
            PathNotebookError::ExecutionFailed("boom".into()),
            "execution failed: boom",
        ),
        (
            PathNotebookError::Timeout("msg-1".into()),
            "reply deadline exceeded: msg-1",
        ),
        (
            PathNotebookError::Adapter(Box::new(PathNotebookError::NotFound("x".into()))),
            "adapter error: reference not found: x",
        ),
    ];
    for (err, expected) in cases {
        assert_eq!(err.to_string(), expected);
    }
    let err = PathNotebookError::Adapter(Box::new(PathNotebookError::Timeout("t".into())));
    assert_eq!(
        std::error::Error::source(&err).map(|s| s.to_string()),
        Some("reply deadline exceeded: t".to_string())
    );
}
