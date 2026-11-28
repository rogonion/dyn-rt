//! Domain-layer suite for path-notebook (ADR 0004/0009): tests mirror
//! `src/domain/` — `reference.rs` (the reference vocabulary keys + the
//! `PathNotebookRegistry` port re-exports).

use dyn_rt_path_notebook::domain::{
    REFERENCE_KERNELS, REFERENCE_LOCATORS, REFERENCE_SCHEME, SCHEME_CELL, SCHEME_FN,
};
use dyn_rt_test_support::{TestReport, new_test_title};

struct KeyCase {
    test_title: Option<String>,
    actual: &'static str,
    expected: &'static str,
}

fn key_cases() -> Vec<KeyCase> {
    vec![
        KeyCase {
            test_title: Some("reference scheme key is \"scheme\"".to_string()),
            actual: REFERENCE_SCHEME,
            expected: "scheme",
        },
        KeyCase {
            test_title: Some("reference locator-hint key is \"locators\"".to_string()),
            actual: REFERENCE_LOCATORS,
            expected: "locators",
        },
        KeyCase {
            test_title: Some("reference kernel-hint key is \"kernels\"".to_string()),
            actual: REFERENCE_KERNELS,
            expected: "kernels",
        },
        KeyCase {
            test_title: Some(
                "cell scheme is \"cell\" (not a reserved keyword in any language)".to_string(),
            ),
            actual: SCHEME_CELL,
            expected: "cell",
        },
        KeyCase {
            test_title: Some("fn scheme is \"fn\"-routed via the fn locator".to_string()),
            actual: SCHEME_FN,
            expected: "fn",
        },
    ]
}

#[test]
fn reference_vocabulary_cases() {
    let test_data = key_cases();
    let mut report = TestReport::new(
        "reference_vocabulary_cases",
        "Domain suite for src/domain/reference.rs: the reference vocabulary keys",
    );
    for case in &test_data {
        let title = new_test_title!(case.test_title.clone());
        report.begin_case(title);
        if case.actual != case.expected {
            report.fail_case(format!(
                "key: expected {:?}, got {:?}",
                case.expected, case.actual
            ));
        }
    }
    report.finish();
}
