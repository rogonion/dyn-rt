//! Data-driven suite for the metadatamodel `rows` subdomain (ADR 0004/0009):
//! src/rows/{domain,application}.rs — the row-map table (RowTable), 2D
//! conversions, and the streaming writer/reader.

use dyn_rt_metadatamodel::groupindex::render_stable_string;
use dyn_rt_metadatamodel::rows::{
    FlattenedTable, Row, RowTable, RowTableReader, RowTableWriter, clone_row, clone_rows,
    empty_cell, from_2d, row_from_2d, row_to_2d, to_2d,
};
use dyn_rt_reflect::{Reflect, box_reflect};
use dyn_rt_test_support::{TestReport, new_test_title};

fn columns() -> Vec<String> {
    vec![
        "'1.ID'".to_string(),
        "'1.Name'".to_string(),
        "'1.Skills'@0".to_string(),
        "'1.Skills'@1".to_string(),
    ]
}

fn cells(values: Vec<Box<dyn Reflect>>) -> Vec<Box<dyn Reflect>> {
    values
}

fn render_row(row: &Row, table: &RowTable) -> Vec<String> {
    table
        .columns
        .iter()
        .map(|key| match row.get(key) {
            Some(cell) => render_stable_string(cell.as_ref()),
            None => "<missing>".to_string(),
        })
        .collect()
}

/// One single-row stack/queue operation on a RowTable.
enum RowOp {
    PushBack(i64),
    PushFront(i64),
    InsertAt(usize, i64),
    PopBack,
    PopFront,
    RemoveAt(usize),
    Flush,
}

enum RowsOp {
    /// from_2d then read back positionally via to_2d — roundtrip render
    From2dRoundtrip {
        table: FlattenedTable,
        expected: Vec<Vec<String>>,
    },
    /// from_2d with a width mismatch — error needle
    From2dWidthError { needle: &'static str },
    /// to_2d fills missing keys with the empty-sequence placeholder
    To2dMissingKey,
    /// writer push_cells + flush_into + reader iteration
    WriterReaderStream { expected: Vec<Vec<String>> },
    /// clone_row / clone_rows are structural (reflect_clone per cell)
    CloneRows,
    /// scripted stack/queue ops; expected = final rendered rows (ID column)
    RowManagement {
        ops: Vec<RowOp>,
        expected: Vec<String>,
    },
    /// single-row 2D <-> map helpers roundtrip
    Row2dHelpers { expected: Vec<String> },
}

struct RowsCase {
    test_title: Option<String>,
    op: RowsOp,
}

macro_rules! rows_case {
    ($op:expr $(, test_title = $title:expr)?) => {
        RowsCase {
            test_title: None $(.or(Some($title.to_string())))?,
            op: $op,
        }
    };
}

#[test]
fn rows_cases() {
    let test_data: Vec<RowsCase> = vec![
        rows_case!(
            RowsOp::From2dRoundtrip {
                table: vec![
                    cells(vec![
                        box_reflect(1i64),
                        box_reflect("Ann".to_string()),
                        box_reflect("rust".to_string()),
                        box_reflect("go".to_string()),
                    ]),
                    cells(vec![
                        box_reflect(2i64),
                        box_reflect("Bo".to_string()),
                        box_reflect("c".to_string()),
                        empty_cell(),
                    ]),
                ],
                expected: vec![
                    vec![
                        "1".to_string(),
                        "Ann".to_string(),
                        "rust".to_string(),
                        "go".to_string()
                    ],
                    vec![
                        "2".to_string(),
                        "Bo".to_string(),
                        "c".to_string(),
                        "[]".to_string()
                    ],
                ],
            },
            test_title = "from_2d keys cells by column, to_2d renders them back in column order"
        ),
        rows_case!(
            RowsOp::From2dWidthError {
                needle: "has 3 cells but 4 columns",
            },
            test_title = "from_2d rejects a row whose width differs from the columns"
        ),
        rows_case!(
            RowsOp::To2dMissingKey,
            test_title = "to_2d renders a missing key as the empty-sequence placeholder"
        ),
        rows_case!(
            RowsOp::WriterReaderStream {
                expected: vec![
                    vec![
                        "1".to_string(),
                        "Ann".to_string(),
                        "rust".to_string(),
                        "go".to_string()
                    ],
                    vec![
                        "2".to_string(),
                        "Bo".to_string(),
                        "c".to_string(),
                        "[]".to_string()
                    ],
                ],
            },
            test_title = "writer push_cells -> flush_into -> reader iterates rows in order"
        ),
        rows_case!(
            RowsOp::CloneRows,
            test_title = "clone_row/clone_rows produce independent structural copies"
        ),
        rows_case!(
            RowsOp::RowManagement {
                ops: vec![
                    RowOp::PushBack(1),
                    RowOp::PushBack(2),
                    RowOp::PushFront(0),
                    RowOp::InsertAt(2, 99),
                    RowOp::PopBack,
                    RowOp::PopFront,
                    RowOp::PushBack(3),
                    RowOp::RemoveAt(1),
                ],
                expected: vec!["1".to_string(), "3".to_string()],
            },
            test_title = "push front/back/at index, pop front/back, remove at index"
        ),
        rows_case!(
            RowsOp::RowManagement {
                ops: vec![RowOp::PushBack(1), RowOp::PushBack(2), RowOp::Flush],
                expected: vec![],
            },
            test_title = "flush_rows drains all rows and keeps the columns"
        ),
        rows_case!(
            RowsOp::Row2dHelpers {
                expected: vec![
                    "5".to_string(),
                    "Eve".to_string(),
                    "[]".to_string(),
                    "[]".to_string()
                ],
            },
            test_title = "row_from_2d / row_to_2d convert a single row both ways"
        ),
    ];

    let mut report = TestReport::new(
        "rows_cases",
        "rows RowTable: 2D conversions, placeholder, streaming writer/reader (src/rows)",
    );
    for case in &test_data {
        report.begin_case(new_test_title!(case.test_title));
        match &case.op {
            RowsOp::From2dRoundtrip { table, expected } => {
                let result = from_2d(&columns(), table);
                match result {
                    Err(err) => report.fail_case(format!("unexpected error: {err}")),
                    Ok(row_table) => {
                        let back = to_2d(&row_table);
                        let got: Vec<Vec<String>> = back
                            .iter()
                            .map(|row| {
                                row.iter()
                                    .map(|cell| render_stable_string(cell.as_ref()))
                                    .collect()
                            })
                            .collect();
                        if got != *expected {
                            report.fail_case(format!(
                                "roundtrip: expected {expected:?}, got {got:?}"
                            ));
                        }
                    }
                }
            }
            RowsOp::From2dWidthError { needle } => {
                let bad: FlattenedTable = vec![cells(vec![
                    box_reflect(1i64),
                    box_reflect("Ann".to_string()),
                    box_reflect("rust".to_string()),
                ])];
                match from_2d(&columns(), &bad) {
                    Err(err) if err.to_string().contains(needle) => {}
                    other => report.fail_case(format!(
                        "expected error containing {needle:?}, got {other:?}"
                    )),
                }
            }
            RowsOp::To2dMissingKey => {
                let mut row: Row = std::collections::HashMap::new();
                row.insert("'1.ID'".to_string(), box_reflect(7i64));
                let mut table = RowTable::new(columns());
                table.push_row(row);
                let back = to_2d(&table);
                let got: Vec<String> = back[0]
                    .iter()
                    .map(|cell| render_stable_string(cell.as_ref()))
                    .collect();
                let expected = vec![
                    "7".to_string(),
                    "[]".to_string(),
                    "[]".to_string(),
                    "[]".to_string(),
                ];
                if got != expected {
                    report.fail_case(format!("missing keys: expected {expected:?}, got {got:?}"));
                }
            }
            RowsOp::WriterReaderStream { expected } => {
                let mut writer = RowTableWriter::new(columns());
                let rows_in: FlattenedTable = vec![
                    cells(vec![
                        box_reflect(1i64),
                        box_reflect("Ann".to_string()),
                        box_reflect("rust".to_string()),
                        box_reflect("go".to_string()),
                    ]),
                    cells(vec![
                        box_reflect(2i64),
                        box_reflect("Bo".to_string()),
                        box_reflect("c".to_string()),
                        empty_cell(),
                    ]),
                ];
                for row in &rows_in {
                    if let Err(err) = writer.push_cells(row) {
                        report.fail_case(format!("push_cells failed: {err}"));
                    }
                }
                let mut target = RowTable::new(vec![]);
                writer.flush_into(&mut target);
                if !writer.table().is_empty() {
                    report.fail_case("flush_into should drain the writer".to_string());
                }
                if target.column_index("'1.Skills'@1") != Some(3) {
                    report.fail_case(format!(
                        "column_index wrong: {:?}",
                        target.column_index("'1.Skills'@1")
                    ));
                }
                let reader = RowTableReader::new(&target);
                if reader.remaining() != 2 {
                    report.fail_case(format!("remaining: expected 2, got {}", reader.remaining()));
                }
                let got: Vec<Vec<String>> = reader.map(|row| render_row(row, &target)).collect();
                if got != *expected {
                    report.fail_case(format!("stream: expected {expected:?}, got {got:?}"));
                }
            }
            RowsOp::CloneRows => {
                let mut row: Row = std::collections::HashMap::new();
                row.insert("'1.ID'".to_string(), box_reflect(9i64));
                let rows = vec![row];
                let cloned = clone_rows(&rows);
                let original_cell = rows[0].get("'1.ID'").unwrap();
                let cloned_cell = cloned[0].get("'1.ID'").unwrap();
                if render_stable_string(original_cell.as_ref())
                    != render_stable_string(cloned_cell.as_ref())
                {
                    report.fail_case("cloned cell differs".to_string());
                }
                // structural independence: values are distinct boxes
                if std::ptr::eq(original_cell.as_ref(), cloned_cell.as_ref()) {
                    report.fail_case("clone_row should deep-clone cells".to_string());
                }
                let single = clone_row(&rows[0]);
                if !single.contains_key("'1.ID'") {
                    report.fail_case("clone_row lost a key".to_string());
                }
            }
            RowsOp::RowManagement { ops, expected } => {
                let mut table = RowTable::new(vec!["'1.ID'".to_string()]);
                for op in ops {
                    match op {
                        RowOp::PushBack(v) => table.push_row(id_row(*v)),
                        RowOp::PushFront(v) => table.push_row_front(id_row(*v)),
                        RowOp::InsertAt(i, v) => table.insert_row_at(*i, id_row(*v)),
                        RowOp::PopBack => {
                            table.pop_row();
                        }
                        RowOp::PopFront => {
                            table.pop_row_front();
                        }
                        RowOp::RemoveAt(i) => {
                            table.remove_row_at(*i);
                        }
                        RowOp::Flush => {
                            table.flush_rows();
                        }
                    }
                }
                let got: Vec<String> = table
                    .rows
                    .iter()
                    .map(|row| render_stable_string(row.get("'1.ID'").unwrap().as_ref()))
                    .collect();
                if got != *expected {
                    report.fail_case(format!("row ops: expected {expected:?}, got {got:?}"));
                }
                if table.columns != vec!["'1.ID'".to_string()] {
                    report.fail_case(format!(
                        "columns must survive row ops: got {:?}",
                        table.columns
                    ));
                }
            }
            RowsOp::Row2dHelpers { expected } => {
                let cells_in = vec![
                    box_reflect(5i64),
                    box_reflect("Eve".to_string()),
                    empty_cell(),
                    empty_cell(),
                ];
                match row_from_2d(&columns(), &cells_in) {
                    Err(err) => report.fail_case(format!("row_from_2d failed: {err}")),
                    Ok(row) => {
                        // drop two keys to show row_to_2d's placeholder on missing keys
                        let mut sparse: Row = std::collections::HashMap::new();
                        sparse.insert("'1.ID'".to_string(), box_reflect(5i64));
                        sparse.insert("'1.Name'".to_string(), box_reflect("Eve".to_string()));
                        let _ = row;
                        let back = row_to_2d(&columns(), &sparse);
                        let got: Vec<String> = back
                            .iter()
                            .map(|cell| render_stable_string(cell.as_ref()))
                            .collect();
                        if got != *expected {
                            report.fail_case(format!(
                                "row helpers: expected {expected:?}, got {got:?}"
                            ));
                        }
                    }
                }
            }
        }
    }
    report.finish();
}

fn id_row(id: i64) -> Row {
    let mut row: Row = std::collections::HashMap::new();
    row.insert("'1.ID'".to_string(), box_reflect(id));
    row
}
