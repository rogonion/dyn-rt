//! Data-driven suite for the jupyter-protocol application, nbformat side
//! (ADR 0004/0009): src/application/nbformat.rs — validate_notebook.

use crate::common::{code_cell, sample_notebook};
use dyn_rt_jupyter_protocol::application::validate_notebook;
use dyn_rt_jupyter_protocol::domain::{JsonSeq, Notebook, nb};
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

#[test]
fn application_nbformat_cases() {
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
    ];
    let mut report = TestReport::new(
        "application_nbformat_cases",
        "jupyter-protocol application nbformat: validate_notebook (src/application/nbformat.rs)",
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
