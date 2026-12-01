//! Adapter suite for `src/adapters/nbformat.rs` (ADR 0004/0009):
//! `validate_notebook` — the official nbformat v4 schema over IN-MEMORY
//! reflected documents (in-code case table) — plus `validate_json` over the
//! checked-in `libs/schemas/dynrt/v1/` schema assets and their examples.

use dyn_rt_jupyter_notebook_runtime::adapters::server::file_store::nbformat::{
    NBFORMAT_V4_SCHEMA_JSON, validate_json, validate_notebook,
};
use dyn_rt_jupyter_notebook_runtime::domain::wire::DIRECTIVE_MIME;
use dyn_rt_jupyter_notebook_runtime::{EntityMap, entity_map};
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
                doc.insert("cells", dyn_rt_jupyter_notebook_runtime::box_reflect(vec![cell]));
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
                doc.insert("cells", dyn_rt_jupyter_notebook_runtime::box_reflect(vec![cell]));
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
                    dyn_rt_jupyter_notebook_runtime::box_reflect(dyn_rt_reflect::adapters::unknown::Native::new(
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
        "Adapter suite for src/adapters/nbformat.rs: validate_notebook over in-code entity documents",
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

// ---------------------------------------------------------------------------
// The dyn-rt v1 schema assets: every example under libs/schemas/dynrt/v1/examples
// validates against its schema (and the invalid one fails)
// ---------------------------------------------------------------------------

fn schemas_dir() -> std::path::PathBuf {
    [env!("CARGO_MANIFEST_DIR"), "../../schemas/dynrt/v1"]
        .iter()
        .collect()
}

fn load_json(path: &std::path::Path) -> serde_json::Value {
    let text = std::fs::read_to_string(path).expect("schema/example file must exist");
    serde_json::from_str(&text).expect("schema/example must be valid JSON")
}

struct AssetCase {
    test_title: Option<String>,
    schema: &'static str,
    example: &'static str,
    expect_valid: bool,
}

#[test]
fn dynrt_schema_asset_cases() {
    let test_data: Vec<AssetCase> = vec![
        AssetCase {
            test_title: Some("callable cell example validates against cell.dynrt.v1".to_string()),
            schema: "cell.dynrt.v1.schema.json",
            example: "examples/cell-callable.json",
            expect_valid: true,
        },
        AssetCase {
            test_title: Some(
                "script cell with kernel hint validates against cell.dynrt.v1".to_string(),
            ),
            schema: "cell.dynrt.v1.schema.json",
            example: "examples/cell-script-kernel-hint.json",
            expect_valid: true,
        },
        AssetCase {
            test_title: Some("file-store reference by cell id validates".to_string()),
            schema: "reference.notebook-file-store.v1.schema.json",
            example: "examples/reference.notebook-file-store.json",
            expect_valid: true,
        },
        AssetCase {
            test_title: Some(
                "file-store reference by index (with routing key) validates".to_string(),
            ),
            schema: "reference.notebook-file-store.v1.schema.json",
            example: "examples/reference.notebook-file-store.index.json",
            expect_valid: true,
        },
        AssetCase {
            test_title: Some("fn reference validates".to_string()),
            schema: "reference.fn.v1.schema.json",
            example: "examples/reference.fn.json",
            expect_valid: true,
        },
        AssetCase {
            test_title: Some("fn dispatcher descriptor validates".to_string()),
            schema: "descriptor.v1.schema.json",
            example: "examples/descriptor.fn-dispatcher.json",
            expect_valid: true,
        },
        AssetCase {
            test_title: Some("notebook-file-store locator descriptor validates".to_string()),
            schema: "descriptor.v1.schema.json",
            example: "examples/descriptor.notebook-file-store.json",
            expect_valid: true,
        },
        AssetCase {
            test_title: Some(
                "hooks entity (begin/output/end callable cells) validates".to_string(),
            ),
            schema: "hooks.v1.schema.json",
            example: "examples/hooks.json",
            expect_valid: true,
        },
        AssetCase {
            test_title: Some("descriptor with legacy kind \"kernel\" is rejected".to_string()),
            schema: "descriptor.v1.schema.json",
            example: "examples/invalid.descriptor.kind.json",
            expect_valid: false,
        },
    ];

    let mut report = TestReport::new(
        "dynrt_schema_asset_cases",
        "libs/schemas/dynrt/v1 assets: each example validates against its schema via validate_json (jsonschema, draft-04)",
    );
    for case in &test_data {
        let title = new_test_title!(case.test_title.clone());
        report.begin_case(title.clone());
        let schema = load_json(&schemas_dir().join(case.schema));
        let example = load_json(&schemas_dir().join(case.example));
        let schema_text = serde_json::to_string(&schema).expect("re-serialize schema");
        let outcome = validate_json(&schema_text, &example);
        match (outcome, case.expect_valid) {
            (Ok(()), true) => {}
            (Ok(()), false) => report.fail_case("expected schema violation, got Ok".to_string()),
            (Err(err), true) => report.fail_case(format!("unexpected schema violation: {err}")),
            (Err(_), false) => {}
        }
    }
    report.finish();
}

// ---------------------------------------------------------------------------
// The full extended notebook example: official nbformat schema + dynrt layers
// ---------------------------------------------------------------------------

fn notebook_example() -> serde_json::Value {
    load_json(&schemas_dir().join("examples/notebook.extended.v1.ipynb"))
}

fn schema_text(file: &str) -> String {
    serde_json::to_string(&load_json(&schemas_dir().join(file))).expect("re-serialize schema")
}

/// The whole extended notebook validates against the OFFICIAL nbformat v4 schema.
fn check_notebook_nbformat() -> Result<(), String> {
    validate_json(NBFORMAT_V4_SCHEMA_JSON, &notebook_example())
}

/// A code cell missing its required `outputs` fails the official nbformat schema.
fn check_notebook_nbformat_broken() -> Result<(), String> {
    let mut nb = notebook_example();
    nb["cells"][1]
        .as_object_mut()
        .expect("cell")
        .remove("outputs");
    validate_json(NBFORMAT_V4_SCHEMA_JSON, &nb)
}

/// Every cell of the extended notebook validates against cell.dynrt.v1.
fn check_notebook_cells_dynrt() -> Result<(), String> {
    let schema = schema_text("cell.dynrt.v1.schema.json");
    let nb = notebook_example();
    for cell in nb["cells"].as_array().expect("cells array") {
        validate_json(&schema, cell)?;
    }
    Ok(())
}

/// Every metadata.dynrt fragment (notebook-level + per-cell) validates against dynrt.v1.
fn check_notebook_dynrt_fragments() -> Result<(), String> {
    let schema = schema_text("dynrt.v1.schema.json");
    let nb = notebook_example();
    if let Some(dynrt) = nb["metadata"].get("dynrt") {
        validate_json(&schema, dynrt)?;
    }
    for cell in nb["cells"].as_array().expect("cells array") {
        if let Some(dynrt) = cell["metadata"].get("dynrt") {
            validate_json(&schema, dynrt)?;
        }
    }
    Ok(())
}

struct ExtendedNotebookCase {
    test_title: Option<String>,
    check: fn() -> Result<(), String>,
    expect_valid: bool,
}

#[test]
fn dynrt_extended_notebook_cases() {
    let test_data: Vec<ExtendedNotebookCase> = vec![
        ExtendedNotebookCase {
            test_title: Some(
                "the full extended notebook (markdown + script + callable cells, stream/execute_result outputs, directive mime) validates against the official nbformat v4 schema"
                    .to_string(),
            ),
            check: check_notebook_nbformat,
            expect_valid: true,
        },
        ExtendedNotebookCase {
            test_title: Some(
                "a code cell missing required outputs fails the official nbformat schema"
                    .to_string(),
            ),
            check: check_notebook_nbformat_broken,
            expect_valid: false,
        },
        ExtendedNotebookCase {
            test_title: Some("every cell of the extended notebook validates against cell.dynrt.v1".to_string()),
            check: check_notebook_cells_dynrt,
            expect_valid: true,
        },
        ExtendedNotebookCase {
            test_title: Some(
                "every metadata.dynrt fragment (notebook-level runtime routing + per-cell contract/fn/args/kernel) validates against dynrt.v1"
                    .to_string(),
            ),
            check: check_notebook_dynrt_fragments,
            expect_valid: true,
        },
    ];

    let mut report = TestReport::new(
        "dynrt_extended_notebook_cases",
        "libs/schemas/dynrt/v1/examples/notebook.extended.v1.ipynb: official nbformat v4 schema + the dynrt v1 layers over the full notebook",
    );
    for case in &test_data {
        let title = new_test_title!(case.test_title.clone());
        report.begin_case(title.clone());
        match ((case.check)(), case.expect_valid) {
            (Ok(()), true) => {}
            (Ok(()), false) => report.fail_case("expected schema violation, got Ok".to_string()),
            (Err(err), true) => report.fail_case(format!("unexpected schema violation: {err}")),
            (Err(_), false) => {}
        }
    }
    report.finish();
}
