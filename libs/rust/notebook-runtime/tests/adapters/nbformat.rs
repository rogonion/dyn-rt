//! Adapter suite for `src/adapters/nbformat.rs` (ADR 0004/0009):
//! `validate_notebook` — the official nbformat v4 schema over IN-MEMORY
//! reflected documents (in-code case table, no fixtures needed).

use dyn_rt_notebook_runtime::adapters::nbformat::validate_notebook;
use dyn_rt_notebook_runtime::domain::nbformat::DIRECTIVE_MIME;
use dyn_rt_notebook_runtime::{EntityMap, entity_map};
use dyn_rt_test_support::{TestReport, new_test_title};

// ---------------------------------------------------------------------------
// validate_notebook: the same official schema over IN-MEMORY reflected docs
// ---------------------------------------------------------------------------

/// An in-code notebook document shaped like the hello.ipynb fixture, with a
/// given cell_type for the single code cell.
fn notebook_entity(cell_type: &str) -> EntityMap {
    entity_map! {
        "nbformat" => 4i64,
        "nbformat_minor" => 5i64,
        "metadata" => entity_map! { "language_info" => entity_map! { "name" => "rust".to_string() } },
        "cells" => vec![
            entity_map! {
                "cell_type" => cell_type.to_string(),
                "id" => "c1".to_string(),
                "source" => "print(1)\n".to_string(),
                "metadata" => entity_map! {},
                "outputs" => Vec::<EntityMap>::new(),
                "execution_count" => 1i64,
            },
        ],
    }
}

struct ValidateCase {
    test_title: Option<String>,
    doc: fn() -> EntityMap,
    expected_error_contains: Option<String>,
}

#[test]
fn validate_notebook_in_memory_cases() {
    let test_data: Vec<ValidateCase> = vec![
        ValidateCase {
            test_title: Some("in-code notebook entity passes the official schema".to_string()),
            doc: || notebook_entity("code"),
            expected_error_contains: None,
        },
        ValidateCase {
            test_title: Some(
                "in-code notebook with a bogus cell_type fails the official schema".to_string(),
            ),
            doc: || notebook_entity("bogus"),
            expected_error_contains: Some("invalid notebook".to_string()),
        },
        ValidateCase {
            test_title: Some(
                "cell+output structure (stream output, execute_result with directive mime) complies with the nb schema"
                    .to_string(),
            ),
            doc: || {
                let mut doc = notebook_entity("code");
                // rebuild the single cell with a real stream + execute_result output pair
                let outputs: Vec<EntityMap> = vec![
                    entity_map! {
                        "output_type" => "stream".to_string(),
                        "name" => "stdout".to_string(),
                        "text" => "1\n".to_string(),
                    },
                    entity_map! {
                        "output_type" => "execute_result".to_string(),
                        "execution_count" => 1i64,
                        "data" => entity_map! {
                            "text/plain" => "1".to_string(),
                            DIRECTIVE_MIME => entity_map! {
                                "kind" => "invoke".to_string(),
                                "notebook" => "hello.ipynb".to_string(),
                                "cell" => "c2".to_string(),
                            },
                        },
                        "metadata" => entity_map! {},
                    },
                ];
                let cell = entity_map! {
                    "cell_type" => "code".to_string(),
                    "id" => "c1".to_string(),
                    "source" => "print(1)\n".to_string(),
                    "metadata" => entity_map! {},
                    "execution_count" => 1i64,
                    "outputs" => outputs,
                };
                doc.insert("cells", dyn_rt_notebook_runtime::box_reflect(vec![cell]));
                doc
            },
            expected_error_contains: None,
        },
        ValidateCase {
            test_title: Some("output with unknown output_type fails the nb schema".to_string()),
            doc: || {
                let mut doc = notebook_entity("code");
                let cell = entity_map! {
                    "cell_type" => "code".to_string(),
                    "id" => "c1".to_string(),
                    "source" => "x".to_string(),
                    "metadata" => entity_map! {},
                    "execution_count" => 1i64,
                    "outputs" => vec![entity_map! {
                        "output_type" => "teleport".to_string(),
                    }],
                };
                doc.insert("cells", dyn_rt_notebook_runtime::box_reflect(vec![cell]));
                doc
            },
            expected_error_contains: Some("invalid notebook".to_string()),
        },
        ValidateCase {
            test_title: Some(
                "non-JSON-representable payload (Native) is an explicit error, never dropped"
                    .to_string(),
            ),
            doc: || {
                let mut doc = notebook_entity("code");
                doc.insert(
                    "payload",
                    dyn_rt_notebook_runtime::box_reflect(dyn_rt_reflect::adapters::unknown::Native::new(
                        42i64,
                    )),
                );
                doc
            },
            expected_error_contains: Some("not JSON-representable".to_string()),
        },
    ];

    let mut report = TestReport::new(
        "validate_notebook_in_memory_cases",
        "Adapter suite for src/adapters/locators/file_store.rs: validate_notebook over in-code entity documents",
    );
    for case in &test_data {
        let title = new_test_title!(case.test_title.clone());
        report.begin_case(title.clone());
        let outcome = validate_notebook(&(case.doc)());
        match (&outcome, &case.expected_error_contains) {
            (Ok(()), None) => {}
            (Ok(()), Some(want)) => {
                report.fail_case(format!("expected error containing {want:?}, got Ok"))
            }
            (Err(err), Some(want)) => {
                if !err.to_string().contains(want.as_str()) {
                    report.fail_case(format!("error: expected to contain {want:?}, got {err}"));
                }
            }
            (Err(err), None) => report.fail_case(format!("unexpected error: {err}")),
        }
    }
    report.finish();
}
