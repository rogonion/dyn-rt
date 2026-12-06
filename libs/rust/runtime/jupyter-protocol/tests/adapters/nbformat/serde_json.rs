//! Data-driven suite for the jupyter-protocol SERDE_JSON ADAPTER
//! (ADR 0004/0009): src/adapters/nbformat/serde_json.rs — the NotebookCodec port over
//! shared real-world `.ipynb` fixtures from `libs/testdata/nbformat/`:
//! from_json -> validate -> to_json -> JSON-equal round trip, plus error
//! cases (malformed JSON, non-JSON shapes on the way out).

use crate::common::testdata;
use dyn_rt_jupyter_protocol::adapters::nbformat::serde_json::SerdeJsonNotebookCodec;
use dyn_rt_jupyter_protocol::application::validate_notebook;
use dyn_rt_jupyter_protocol::domain::{JsonSeq, Notebook, NotebookCodec, nb};
use dyn_rt_reflect::{EntityMap, entity_map};
use dyn_rt_test_support::{TestReport, new_test_title};
use std::collections::HashMap;

struct CodecCase {
    test_title: Option<String>,
    run: fn() -> String,
    expected: &'static str,
}

macro_rules! codec_case {
    ($run:expr, $expected:expr $(, test_title = $title:expr)?) => {
        CodecCase {
            test_title: None $(.or(Some($title.to_string())))?,
            run: $run,
            expected: $expected,
        }
    };
}

fn codec() -> SerdeJsonNotebookCodec {
    SerdeJsonNotebookCodec
}

/// Round-trips a fixture file: from_json -> validate -> to_json -> parse both
/// sides with serde_json and compare as Values. Returns "ok|<cells>".
fn roundtrip(file: &str) -> String {
    let text = testdata(file);
    let notebook = match codec().from_json(&text) {
        Ok(n) => n,
        Err(e) => return format!("from_json error: {e}"),
    };
    if let Err(e) = validate_notebook(&notebook) {
        return format!("validate error: {e}");
    }
    let cells = notebook.cell_count();
    let back = match codec().to_json(&notebook) {
        Ok(s) => s,
        Err(e) => return format!("to_json error: {e}"),
    };
    let original: serde_json::Value = serde_json::from_str(&text).expect("fixture is JSON");
    let reencoded: serde_json::Value = serde_json::from_str(&back).expect("re-encoded is JSON");
    if original != reencoded {
        return format!("roundtrip mismatch for {file}");
    }
    format!("ok|{cells}")
}

#[test]
fn serde_json_codec_cases() {
    let test_data: Vec<CodecCase> = vec![
        codec_case!(
            || roundtrip("minimal.ipynb"),
            "ok|1",
            test_title = "minimal.ipynb: from_json -> validate -> to_json round trip"
        ),
        codec_case!(
            || roundtrip("kitchen-sink.ipynb"),
            "ok|3",
            test_title = "kitchen-sink.ipynb: markdown+code(outputs)+raw cells round trip"
        ),
        codec_case!(
            || {
                let text = testdata("kitchen-sink.ipynb");
                let notebook = codec().from_json(&text).unwrap();
                let code_cell = notebook.cell(1).unwrap();
                format!(
                    "{}|{}",
                    code_cell.get_str(nb::CELL_TYPE).unwrap(),
                    code_cell.get_str(nb::CELL_ID).unwrap()
                )
            },
            "code|code-0002",
            test_title = "parsed tree exposes cell type/id through EntityMap accessors"
        ),
        codec_case!(
            || {
                let text = testdata("kitchen-sink.ipynb");
                let notebook = codec().from_json(&text).unwrap();
                let outputs = notebook.cell(1).unwrap().get(nb::OUTPUTS).unwrap();
                let seq = dyn_rt_reflect::as_sequence(outputs).unwrap();
                let kinds: Vec<String> = seq
                    .reflect_iter()
                    .map(|o| {
                        o.reflect_as_any()
                            .downcast_ref::<EntityMap>()
                            .and_then(|m| m.get_str("output_type"))
                            .unwrap()
                            .to_string()
                    })
                    .collect();
                kinds.join(",")
            },
            "stream,execute_result,display_data,error",
            test_title = "output entries keep their output_type order"
        ),
        codec_case!(
            || match codec().from_json("not json at all") {
                Err(e) => e.to_string(),
                Ok(_) => "unexpected ok".to_string(),
            },
            "jupyter codec failed: invalid JSON: expected ident at line 1 column 2",
            test_title = "malformed JSON is a codec error"
        ),
        codec_case!(
            || match codec().from_json("[1, 2, 3]") {
                Err(e) => e.to_string(),
                Ok(_) => "unexpected ok".to_string(),
            },
            "jupyter codec failed: notebook JSON root is not an object",
            test_title = "non-object JSON root is a codec error"
        ),
        codec_case!(
            || {
                // an enum (Option::Some) is not a JSON shape and cannot cross
                let notebook = Notebook::from_map(entity_map! {
                    nb::NBFORMAT => 4i64,
                    nb::NBFORMAT_MINOR => 5i64,
                    nb::CELLS => JsonSeq::new(),
                    "bad" => Some("x".to_string()),
                });
                match codec().to_json(&notebook) {
                    Err(e) => e.to_string(),
                    Ok(_) => "unexpected ok".to_string(),
                }
            },
            "jupyter codec failed: Enum is not a JSON-representable shape",
            test_title = "to_json rejects non-JSON shapes (enum)"
        ),
        codec_case!(
            || {
                // numeric map keys stringify (JSON object keys are strings)
                let mut keyed = HashMap::new();
                keyed.insert(1i64, "one".to_string());
                let notebook = Notebook::from_map(entity_map! {
                    nb::NBFORMAT => 4i64,
                    nb::NBFORMAT_MINOR => 5i64,
                    nb::CELLS => JsonSeq::new(),
                    "bad" => keyed,
                });
                let json = codec().to_json(&notebook).unwrap();
                let value: serde_json::Value = serde_json::from_str(&json).unwrap();
                format!("{}", value["bad"]["1"])
            },
            "\"one\"",
            test_title = "to_json stringifies numeric map keys"
        ),
        codec_case!(
            || {
                // unit scalar crosses as JSON null
                let notebook = Notebook::from_map(entity_map! {
                    nb::NBFORMAT => 4i64,
                    nb::NBFORMAT_MINOR => 5i64,
                    nb::CELLS => JsonSeq::new(),
                    "nothing" => (),
                });
                let json = codec().to_json(&notebook).unwrap();
                let value: serde_json::Value = serde_json::from_str(&json).unwrap();
                format!("{}", value["nothing"].is_null())
            },
            "true",
            test_title = "unit scalar serializes as JSON null"
        ),
    ];
    let mut report = TestReport::new(
        "serde_json_codec_cases",
        "jupyter-protocol serde_json adapter: shared .ipynb fixtures round trip (src/adapters/nbformat/serde_json.rs)",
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
