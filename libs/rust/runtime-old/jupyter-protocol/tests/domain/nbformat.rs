//! Data-driven suite for the jupyter-protocol domain, nbformat side
//! (ADR 0004/0009): src/domain/nbformat.rs — the Notebook (nbformat v4) accessors
//! over a pure-JSON EntityMap tree.

use crate::common::{code_cell, sample_notebook};
use dyn_rt_jupyter_protocol::domain::{Notebook, nb};
use dyn_rt_reflect::EntityMap;
use dyn_rt_test_support::{TestReport, new_test_title};

struct DomainCase {
    test_title: Option<String>,
    run: fn() -> String,
    expected: &'static str,
}

macro_rules! domain_case {
    ($run:expr, $expected:expr $(, test_title = $title:expr)?) => {
        DomainCase {
            test_title: None $(.or(Some($title.to_string())))?,
            run: $run,
            expected: $expected,
        }
    };
}

#[test]
fn domain_nbformat_cases() {
    let test_data: Vec<DomainCase> = vec![
        domain_case!(
            || {
                let notebook = sample_notebook();
                format!(
                    "{}|{}|{}|{}",
                    notebook.nbformat().unwrap(),
                    notebook.nbformat_minor().unwrap(),
                    notebook.cell_count(),
                    notebook
                        .cell(1)
                        .and_then(|c| c.get_str(nb::CELL_TYPE))
                        .unwrap()
                )
            },
            "4|5|2|code",
            test_title = "Notebook accessors: nbformat/minor/cells/cell type"
        ),
        domain_case!(
            || {
                let notebook = sample_notebook();
                let kernelspec = notebook
                    .metadata()
                    .and_then(|m| m.get("kernelspec"))
                    .and_then(|k| k.reflect_as_any().downcast_ref::<EntityMap>())
                    .and_then(|k| k.get_str("name"))
                    .unwrap()
                    .to_string();
                let first_cell_id = notebook
                    .cell(0)
                    .and_then(|c| c.get_str(nb::CELL_ID))
                    .unwrap();
                format!("{kernelspec}|{first_cell_id}")
            },
            "dynrt|md-1",
            test_title = "Notebook metadata + cell id traversal"
        ),
        domain_case!(
            || {
                let empty = Notebook::from_map(EntityMap::new());
                format!("{}|{}", empty.nbformat().is_none(), empty.cell_count())
            },
            "true|0",
            test_title = "empty Notebook: absent nbformat, zero cells"
        ),
        domain_case!(
            || {
                let cell = code_cell("c-9", "src");
                format!(
                    "{}|{}",
                    cell.get_str(nb::CELL_ID).unwrap(),
                    cell.get(nb::OUTPUTS).is_some()
                )
            },
            "c-9|true",
            test_title = "code cell map carries id and outputs"
        ),
    ];
    let mut report = TestReport::new(
        "domain_nbformat_cases",
        "jupyter-protocol domain nbformat: Notebook accessors (src/domain/nbformat.rs)",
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
