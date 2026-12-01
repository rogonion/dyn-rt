//! Adapter suite for `src/adapters/locators/notebook_file_store.rs` (ADR 0004/0009):
//! `NotebookFileStoreLocator` over the crate-local `.ipynb` fixtures in
//! `tests/testdata/notebooks/` (ADR 0004 tier 2 — files, not representable
//! in source). One case table, one loop.

use dyn_rt_jupyter_notebook_runtime::adapters::block_on::block_on;
use dyn_rt_jupyter_notebook_runtime::adapters::server::file_store::locators::notebook_file_store::NotebookFileStoreLocator;
use dyn_rt_jupyter_notebook_runtime::domain::wire::{
    CELL_EXECUTION_COUNT, CELL_ID, CELL_METADATA, CELL_OUTPUTS, CELL_SOURCE, CELL_TYPE,
    DIRECTIVE_MIME, DYNRT_ARGS, DYNRT_CONTRACT, DYNRT_FN, DYNRT_METADATA, REF_CELL, REF_NOTEBOOK,
};
use dyn_rt_jupyter_notebook_runtime::{
    EntityMap, Locator, LocatorError, NotebookRuntimeError, entity_map,
};
use dyn_rt_reflect::{Reflect, as_sequence};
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
    error: Option<NotebookRuntimeError>,
    cell_type: Option<String>,
    id: Option<String>,
    source: Option<String>,
    outputs_len: Option<usize>,
    exec_count_present: Option<bool>,
    exec_count: Option<i64>,
    has_directive: bool,
    contract: Option<String>,
    fn_slug: Option<String>,
    args_width: Option<i64>,
}

/// The cell's metadata.dynrt fields, when present.
fn dynrt_of(cell: &EntityMap) -> Option<&dyn Reflect> {
    cell.get(CELL_METADATA)
        .and_then(|m| m.reflect_as_any().downcast_ref::<EntityMap>())
        .and_then(|m| m.get(DYNRT_METADATA))
}

fn probe(reference: EntityMap) -> Probe {
    let locator = NotebookFileStoreLocator::new(store_root());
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
            contract: None,
            fn_slug: None,
            args_width: None,
        },
        Ok(cell) => {
            let dynrt =
                dynrt_of(&cell).and_then(|d| d.reflect_as_any().downcast_ref::<EntityMap>());
            let contract = dynrt
                .and_then(|d| d.get_str(DYNRT_CONTRACT))
                .map(|s| s.to_string());
            let fn_slug = dynrt
                .and_then(|d| d.get_str(DYNRT_FN))
                .map(|s| s.to_string());
            let args_width = dynrt
                .and_then(|d| d.get(DYNRT_ARGS))
                .and_then(|a| a.reflect_as_any().downcast_ref::<EntityMap>())
                .and_then(|a| a.get_i64("width"));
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
                contract,
                fn_slug,
                args_width,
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
    contract: Option<String>,
    fn_slug: Option<String>,
    args_width: Option<i64>,
}

struct LocateCase {
    test_title: Option<String>,
    reference: EntityMap,
    expected: Expected,
}

#[test]
fn notebook_file_store_locator_cases() {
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
            test_title: Some(
                "a cell with metadata.dynrt.fn gets contract \"fn\" by the loader rule, args visible"
                    .to_string(),
            ),
            reference: reference("callable.ipynb", "fn1"),
            expected: Expected {
                cell_type: Some("code".to_string()),
                id: Some("fn1".to_string()),
                source: Some("".to_string()),
                contract: Some("fn".to_string()),
                fn_slug: Some("charts.draw".to_string()),
                args_width: Some(640),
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
        "notebook_file_store_locator_cases",
        "Adapter suite for src/adapters/locators/notebook_file_store.rs: NotebookFileStoreLocator over tests/testdata/notebooks fixtures",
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
        if let Some(want) = &expected.contract {
            if observed.contract.as_ref() != Some(want) {
                report.fail_case(format!(
                    "contract: expected {want:?}, got {:?}",
                    observed.contract
                ));
            }
        }
        if let Some(want) = &expected.fn_slug {
            if observed.fn_slug.as_ref() != Some(want) {
                report.fail_case(format!(
                    "fn slug: expected {want:?}, got {:?}",
                    observed.fn_slug
                ));
            }
        }
        if let Some(want) = expected.args_width {
            if observed.args_width != Some(want) {
                report.fail_case(format!(
                    "args.width: expected Some({want}), got {:?}",
                    observed.args_width
                ));
            }
        }
    }
    report.finish();
}

// keep the error type import used even if all cases resolve Ok
#[allow(unused)]
fn _assert_error_type(e: LocatorError) -> NotebookRuntimeError {
    e.into()
}
