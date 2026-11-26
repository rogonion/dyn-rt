//! Adapter suite for `src/adapters/file_store.rs` (ADR 0004/0009):
//! `FileStoreLocator` over the crate-local `.ipynb` fixtures in
//! `tests/testdata/notebooks/` (ADR 0004 tier 2 — files, not representable
//! in source). One case table, one loop.

use dyn_rt_reflect::as_sequence;
use dyn_rt_runner::adapters::block_on::block_on;
use dyn_rt_runner::adapters::locators::file_store::{FileStoreLocator, validate_notebook};
use dyn_rt_runner::domain::nbformat::{
    CELL_EXECUTION_COUNT, CELL_ID, CELL_OUTPUTS, CELL_SOURCE, CELL_TYPE, DIRECTIVE_MIME, REF_CELL,
    REF_NOTEBOOK,
};
use dyn_rt_runner::{EntityMap, Locator, LocatorError, RunnerError, entity_map};
use dyn_rt_test_support::{TestReport, new_test_title};

fn store_root() -> std::path::PathBuf {
    [env!("CARGO_MANIFEST_DIR"), "tests/testdata/notebooks"]
        .iter()
        .collect()
}

fn reference(notebook: &str, cell: &str) -> EntityMap {
    entity_map! {
        REF_NOTEBOOK => notebook.to_string(),
        REF_CELL => cell.to_string(),
    }
}

fn reference_index(notebook: &str, index: i64) -> EntityMap {
    entity_map! {
        REF_NOTEBOOK => notebook.to_string(),
        REF_CELL => index,
    }
}

/// What one locate case observes.
struct Probe {
    error: Option<RunnerError>,
    cell_type: Option<String>,
    id: Option<String>,
    source: Option<String>,
    outputs_len: Option<usize>,
    exec_count_present: Option<bool>,
    exec_count: Option<i64>,
    has_directive: bool,
}

fn probe(reference: EntityMap) -> Probe {
    let locator = FileStoreLocator::new(store_root());
    let outcome = block_on(locator.locate(&reference));
    match outcome {
        Err(error) => Probe {
            error: Some(error.into()),
            cell_type: None,
            id: None,
            source: None,
            outputs_len: None,
            exec_count_present: None,
            exec_count: None,
            has_directive: false,
        },
        Ok(cell) => {
            // an execute_result output carrying the directive mime key?
            let has_directive = cell
                .get(CELL_OUTPUTS)
                .and_then(as_sequence)
                .map(|outputs| {
                    outputs.reflect_iter().any(|output| {
                        output
                            .reflect_as_any()
                            .downcast_ref::<EntityMap>()
                            .and_then(|o| o.get("data"))
                            .and_then(|data| data.reflect_as_any().downcast_ref::<EntityMap>())
                            .is_some_and(|data| data.contains_key(DIRECTIVE_MIME))
                    })
                })
                .unwrap_or(false);
            Probe {
                error: None,
                cell_type: cell.get_str(CELL_TYPE).map(|s| s.to_string()),
                id: cell.get_str(CELL_ID).map(|s| s.to_string()),
                source: cell.get_str(CELL_SOURCE).map(|s| s.to_string()),
                outputs_len: cell
                    .get(CELL_OUTPUTS)
                    .and_then(as_sequence)
                    .map(|seq| seq.reflect_length()),
                exec_count_present: Some(cell.contains_key(CELL_EXECUTION_COUNT)),
                exec_count: cell.get_i64(CELL_EXECUTION_COUNT),
                has_directive,
            }
        }
    }
}

#[derive(Default)]
struct Expected {
    error_contains: Option<String>,
    cell_type: Option<String>,
    id: Option<String>,
    source: Option<String>,
    outputs_len: Option<usize>,
    exec_count_present: Option<bool>,
    exec_count: Option<i64>,
    has_directive: Option<bool>,
}

struct LocateCase {
    test_title: Option<String>,
    reference: EntityMap,
    expected: Expected,
}

#[test]
fn file_store_locator_cases() {
    let test_data: Vec<LocateCase> = vec![
        LocateCase {
            test_title: Some(
                "locate a code cell by id: source normalized, outputs and directive visible"
                    .to_string(),
            ),
            reference: reference("hello.ipynb", "c1"),
            expected: Expected {
                cell_type: Some("code".to_string()),
                id: Some("c1".to_string()),
                source: Some("print(1)\n".to_string()),
                outputs_len: Some(2),
                exec_count_present: Some(true),
                exec_count: Some(1),
                has_directive: Some(true),
                ..Expected::default()
            },
        },
        LocateCase {
            test_title: Some(
                "locate a markdown cell by index: multiline source joined".to_string(),
            ),
            reference: reference_index("hello.ipynb", 0),
            expected: Expected {
                cell_type: Some("markdown".to_string()),
                id: Some("md1".to_string()),
                source: Some("# Hello\nworld".to_string()),
                outputs_len: None, // markdown cells carry no outputs key
                exec_count_present: Some(false),
                ..Expected::default()
            },
        },
        LocateCase {
            test_title: Some("null execution_count stays present as unit".to_string()),
            reference: reference_index("hello.ipynb", 2),
            expected: Expected {
                cell_type: Some("code".to_string()),
                id: Some("c2".to_string()),
                source: Some("x = 2".to_string()),
                outputs_len: Some(0),
                exec_count_present: Some(true),
                exec_count: None,
                has_directive: Some(false),
                ..Expected::default()
            },
        },
        LocateCase {
            test_title: Some("unknown cell id is NotFound".to_string()),
            reference: reference("hello.ipynb", "nope"),
            expected: Expected {
                error_contains: Some("reference not found".to_string()),
                ..Expected::default()
            },
        },
        LocateCase {
            test_title: Some("missing notebook file is NotFound".to_string()),
            reference: reference("ghost.ipynb", "c1"),
            expected: Expected {
                error_contains: Some("reference not found".to_string()),
                ..Expected::default()
            },
        },
        LocateCase {
            test_title: Some("non-file scheme is UnsupportedReference".to_string()),
            reference: reference("s3://bucket/nb.ipynb", "c1"),
            expected: Expected {
                error_contains: Some("unsupported reference".to_string()),
                ..Expected::default()
            },
        },
        LocateCase {
            test_title: Some("path traversal out of the root is UnsupportedReference".to_string()),
            reference: reference("../secret.ipynb", "c1"),
            expected: Expected {
                error_contains: Some("unsupported reference".to_string()),
                ..Expected::default()
            },
        },
        LocateCase {
            test_title: Some(
                "reference without a cell selector is UnsupportedReference".to_string(),
            ),
            reference: entity_map! { REF_NOTEBOOK => "hello.ipynb".to_string() },
            expected: Expected {
                error_contains: Some("unsupported reference".to_string()),
                ..Expected::default()
            },
        },
        LocateCase {
            test_title: Some("nbformat v3 document is InvalidNotebook".to_string()),
            reference: reference("invalid_version.ipynb", "c1"),
            expected: Expected {
                error_contains: Some("invalid notebook".to_string()),
                ..Expected::default()
            },
        },
        LocateCase {
            test_title: Some("code cell missing outputs is InvalidNotebook".to_string()),
            reference: reference("bad_cell.ipynb", "c1"),
            expected: Expected {
                error_contains: Some("invalid notebook".to_string()),
                ..Expected::default()
            },
        },
        LocateCase {
            test_title: Some("malformed JSON is InvalidNotebook".to_string()),
            reference: reference("malformed.ipynb", "c1"),
            expected: Expected {
                error_contains: Some("invalid notebook".to_string()),
                ..Expected::default()
            },
        },
    ];

    let mut report = TestReport::new(
        "file_store_locator_cases",
        "Adapter suite for src/adapters/locators/file_store.rs: FileStoreLocator over tests/testdata/notebooks fixtures",
    );
    for case in &test_data {
        let title = new_test_title!(case.test_title.clone());
        report.begin_case(title.clone());
        let observed = probe(case.reference.clone());
        let expected = &case.expected;
        match (&observed.error, &expected.error_contains) {
            (Some(err), Some(want)) => {
                if !err.to_string().contains(want.as_str()) {
                    report.fail_case(format!("error: expected to contain {want:?}, got {err}"));
                }
            }
            (Some(err), None) => report.fail_case(format!("unexpected error: {err}")),
            (None, Some(want)) => {
                report.fail_case(format!("expected error containing {want:?}, got Ok"))
            }
            (None, None) => {}
        }
        if observed.error.is_some() {
            continue;
        }
        if let Some(want) = &expected.cell_type {
            if observed.cell_type.as_ref() != Some(want) {
                report.fail_case(format!(
                    "cell_type: expected {want:?}, got {:?}",
                    observed.cell_type
                ));
            }
        }
        if let Some(want) = &expected.id {
            if observed.id.as_ref() != Some(want) {
                report.fail_case(format!("id: expected {want:?}, got {:?}", observed.id));
            }
        }
        if let Some(want) = &expected.source {
            if observed.source.as_ref() != Some(want) {
                report.fail_case(format!(
                    "source: expected {want:?}, got {:?}",
                    observed.source
                ));
            }
        }
        if let Some(want) = expected.outputs_len {
            if observed.outputs_len != Some(want) {
                report.fail_case(format!(
                    "outputs len: expected Some({want}), got {:?}",
                    observed.outputs_len
                ));
            }
        }
        if let Some(want) = expected.exec_count_present {
            if observed.exec_count_present != Some(want) {
                report.fail_case(format!(
                    "execution_count present: expected {want}, got {:?}",
                    observed.exec_count_present
                ));
            }
        }
        if let Some(want) = expected.exec_count {
            if observed.exec_count != Some(want) {
                report.fail_case(format!(
                    "execution_count: expected Some({want}), got {:?}",
                    observed.exec_count
                ));
            }
        }
        if let Some(want) = expected.has_directive {
            if observed.has_directive != want {
                report.fail_case(format!(
                    "has_directive: expected {want}, got {}",
                    observed.has_directive
                ));
            }
        }
    }
    report.finish();
}

// keep the error type import used even if all cases resolve Ok
#[allow(unused)]
fn _assert_error_type(e: LocatorError) -> RunnerError {
    e.into()
}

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
                doc.insert("cells", dyn_rt_runner::box_reflect(vec![cell]));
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
                doc.insert("cells", dyn_rt_runner::box_reflect(vec![cell]));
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
                    dyn_rt_runner::box_reflect(dyn_rt_reflect::adapters::unknown::Native::new(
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
