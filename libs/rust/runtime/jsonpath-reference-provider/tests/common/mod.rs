//! Shared helpers for the jsonpath-reference-provider test suites (ADR 0009).

// Reflect values are not Send/Sync, so Arc'd indexes are not either — fine for tests.
#![allow(clippy::arc_with_non_send_sync)]
#![allow(dead_code)]

use dyn_rt_jsonpath_reference_provider::adapters::jsonpath_provider::JsonPathReferenceIndex;
use dyn_rt_reference_router_kernel::domain::kernel::Reference;

/// Reads a shared provider fixture from `libs/testdata/jsonpath-reference-provider/`
/// (ADR 0004 tier 2).
pub fn fixture(name: &str) -> String {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../testdata/jsonpath-reference-provider/"
    );
    std::fs::read_to_string(format!("{path}{name}")).expect("testdata file")
}

/// Loads an `.ipynb` fixture and returns its first code cell as
/// `(cell_id, source)`.
pub fn code_cell_of(fixture_name: &str) -> (String, String) {
    use dyn_rt_jupyter_protocol::adapters::nbformat::serde_json::SerdeJsonNotebookCodec;
    use dyn_rt_jupyter_protocol::domain::NotebookCodec;
    use dyn_rt_jupyter_protocol::domain::nb;
    use dyn_rt_reflect::as_sequence;

    let codec = SerdeJsonNotebookCodec;
    let notebook = codec
        .from_json(&fixture(fixture_name))
        .expect("valid ipynb");
    for cell in notebook.cells().expect("cells") {
        if cell.get_str(nb::CELL_TYPE) != Some(nb::CODE) {
            continue;
        }
        let id = cell.get_str(nb::CELL_ID).unwrap_or_default().to_string();
        let source_value = cell.get(nb::SOURCE).expect("source");
        let source = match source_value.reflect_scalar_string() {
            Some(text) => text,
            None => as_sequence(source_value)
                .expect("source sequence")
                .reflect_iter()
                .filter_map(|line| line.reflect_scalar_string())
                .collect(),
        };
        return (id, source);
    }
    panic!("fixture {fixture_name} has no code cell");
}

/// A sample index with three registered references.
pub fn sample_index() -> JsonPathReferenceIndex {
    let index = JsonPathReferenceIndex::new();
    index
        .register(
            "$.refs.add",
            Reference {
                kernel: Some("rust-fn".to_string()),
                code: Some("fn_name = \"add\"".to_string()),
                ..Default::default()
            },
        )
        .unwrap();
    index
        .register(
            "$.refs.greet",
            Reference {
                kernel: Some("rust-fn".to_string()),
                code: Some("fn_name = \"greet\"".to_string()),
                ..Default::default()
            },
        )
        .unwrap();
    index
        .register(
            "$.refs.libadd",
            Reference {
                kernel: Some("rust-fn".to_string()),
                notebook: Some("lib.ipynb".to_string()),
                cell_id: Some("cell-invoke-add".to_string()),
                ..Default::default()
            },
        )
        .unwrap();
    index
}
