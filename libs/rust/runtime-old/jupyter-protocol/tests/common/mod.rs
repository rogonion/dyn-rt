//! Shared helpers for the jupyter-protocol test suites (ADR 0009).

use dyn_rt_jupyter_protocol::domain::{JsonSeq, Notebook, nb};
use dyn_rt_reflect::{EntityMap, box_reflect, entity_map};

/// Reads a shared fixture from `libs/testdata/nbformat/` (ADR 0004 tier 2;
/// shared with the TypeScript port for conformance) byte-identically.
#[allow(dead_code)] // shared helper: not every suite target uses it
pub fn testdata(name: &str) -> String {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../testdata/nbformat/");
    std::fs::read_to_string(format!("{path}{name}")).expect("testdata file")
}

/// A minimal valid code cell map.
#[allow(dead_code)] // shared helper: not every suite target uses it
pub fn code_cell(id: &str, source: &str) -> EntityMap {
    entity_map! {
        nb::CELL_ID => id.to_string(),
        nb::CELL_TYPE => nb::CODE.to_string(),
        nb::SOURCE => source.to_string(),
        nb::METADATA => EntityMap::new(),
        nb::OUTPUTS => JsonSeq::new(),
        nb::EXECUTION_COUNT => (),
    }
}

/// A minimal valid markdown cell map.
#[allow(dead_code)] // shared helper: not every suite target uses it
pub fn markdown_cell(id: &str, source: &str) -> EntityMap {
    entity_map! {
        nb::CELL_ID => id.to_string(),
        nb::CELL_TYPE => nb::MARKDOWN.to_string(),
        nb::SOURCE => source.to_string(),
        nb::METADATA => EntityMap::new(),
    }
}

/// A small valid notebook: one markdown cell + one code cell.
#[allow(dead_code)] // shared helper: not every suite target uses it
pub fn sample_notebook() -> Notebook {
    Notebook::from_map(entity_map! {
        nb::CELLS => JsonSeq(vec![
            box_reflect(markdown_cell("md-1", "# Title\n")),
            box_reflect(code_cell("code-1", "hello\n")),
        ]),
        nb::METADATA => entity_map! {
            "kernelspec" => entity_map! {
                "name" => "dynrt".to_string(),
                "language" => "markdown".to_string(),
                "display_name" => "dyn-rt".to_string(),
            },
        },
        nb::NBFORMAT => 4i64,
        nb::NBFORMAT_MINOR => 5i64,
    })
}

/// An `execute_request` content map with every field set.
#[allow(dead_code)] // shared helper: not every suite target uses it
pub fn full_execute_content() -> EntityMap {
    entity_map! {
        "code" => "# run\n".to_string(),
        "cell_id" => "code-1".to_string(),
        "silent" => false,
        "store_history" => true,
        "allow_stdin" => false,
        "stop_on_error" => true,
        "user_expressions" => entity_map! { "x" => 1i64 },
    }
}
