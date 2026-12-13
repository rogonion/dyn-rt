//! `rows` subdomain application: converting between the positional 2D form
//! ([`FlattenedTable`], the positional 2D form, e.g. CSV-like) and the row-map form ([`RowTable`]), plus the
//! streaming writer/reader so a `RowTable` can sit in the middle of a row
//! pipeline (source rows → from_2d → RowTable → unflatten → tree → flatten
//! → RowTable → to_2d → destination rows).

use dyn_rt_reflect::Reflect;

use super::domain::{FlattenedRow, FlattenedTable, Row, RowTable, clone_row};
use crate::error::MetadatamodelError;

/// The placeholder cell for a missing value: an empty sequence (go's
/// `DefaultEmptyColumn`).
pub fn empty_cell() -> Box<dyn Reflect> {
    Box::new(Vec::<Box<dyn Reflect>>::new())
}

/// Converts ONE positional row (`cells`, cell `i` under `columns[i]`) into
/// its map form. Errors when the width differs from `columns.len()`.
pub fn row_from_2d(
    columns: &[String],
    cells: &[Box<dyn Reflect>],
) -> Result<Row, MetadatamodelError> {
    if cells.len() != columns.len() {
        return Err(MetadatamodelError::Rows {
            message: format!(
                "row has {} cells but {} columns were given",
                cells.len(),
                columns.len()
            ),
        });
    }
    let mut row: Row = HashMap::new();
    for (key, cell) in columns.iter().zip(cells.iter()) {
        row.insert(key.clone(), cell.reflect_clone());
    }
    Ok(row)
}

/// Converts ONE map row into its positional 2D form, following `columns`
/// order; a missing key becomes the empty-sequence placeholder
/// ([`empty_cell`]).
pub fn row_to_2d(columns: &[String], row: &Row) -> FlattenedRow {
    columns
        .iter()
        .map(|key| match row.get(key) {
            Some(cell) => cell.reflect_clone(),
            None => empty_cell(),
        })
        .collect()
}

/// Converts a positional 2D table into a row-map table: `columns[i]` names
/// positional cell `i` of every row. Errors when a row's width differs from
/// `columns.len()`.
pub fn from_2d(columns: &[String], table: &FlattenedTable) -> Result<RowTable, MetadatamodelError> {
    let mut out = RowTable::new(columns.to_vec());
    for (row_index, cells) in table.iter().enumerate() {
        let row = row_from_2d(columns, cells).map_err(|err| match err {
            MetadatamodelError::Rows { message } => MetadatamodelError::Rows {
                message: format!("row {row_index}: {message}"),
            },
            other => other,
        })?;
        out.push_row(row);
    }
    Ok(out)
}

/// Converts a row-map table into the positional 2D form, following
/// `table.columns` order; a missing key becomes the empty-sequence
/// placeholder ([`empty_cell`]).
pub fn to_2d(table: &RowTable) -> FlattenedTable {
    table
        .rows
        .iter()
        .map(|row| row_to_2d(&table.columns, row))
        .collect()
}

// ---------------------------------------------------------------------------
// streaming writer/reader
// ---------------------------------------------------------------------------

use std::collections::HashMap;

/// Incremental row sink: rows are pushed as they arrive (e.g. per database
/// cursor batch) and flushed into a target [`RowTable`], or taken as a whole
/// via [`RowTableWriter::into_table`].
pub struct RowTableWriter {
    table: RowTable,
}

impl RowTableWriter {
    pub fn new(columns: Vec<String>) -> Self {
        RowTableWriter {
            table: RowTable::new(columns),
        }
    }

    pub fn columns(&self) -> &[String] {
        &self.table.columns
    }

    /// Appends a whole row map.
    pub fn push_row(&mut self, row: Row) {
        self.table.push_row(row);
    }

    /// Appends one positional row (cell `i` under `columns[i]`) — the
    /// per-cell streaming form for positional sources.
    pub fn push_cells(&mut self, cells: &[Box<dyn Reflect>]) -> Result<(), MetadatamodelError> {
        let row = row_from_2d(&self.table.columns, cells)?;
        self.table.push_row(row);
        Ok(())
    }

    /// Moves the buffered rows into `target` (leaving the writer empty).
    pub fn flush_into(&mut self, target: &mut RowTable) {
        target.columns = self.table.columns.clone();
        target.rows.append(&mut self.table.rows);
    }

    pub fn table(&self) -> &RowTable {
        &self.table
    }

    pub fn into_table(self) -> RowTable {
        self.table
    }
}

/// Incremental row reader: walks a [`RowTable`] row by row (cells are read
/// by key from each row map).
pub struct RowTableReader<'a> {
    table: &'a RowTable,
    next: usize,
}

impl<'a> RowTableReader<'a> {
    pub fn new(table: &'a RowTable) -> Self {
        RowTableReader { table, next: 0 }
    }

    pub fn columns(&self) -> &'a [String] {
        &self.table.columns
    }

    pub fn column_index(&self, key: &str) -> Option<usize> {
        self.table.column_index(key)
    }

    pub fn remaining(&self) -> usize {
        self.table.rows.len() - self.next
    }

    /// Reads one cell of the current row by column key.
    pub fn cell(&self, column: &str) -> Option<&dyn Reflect> {
        self.table
            .rows
            .get(self.next)?
            .get(column)
            .map(|c| c.as_ref())
    }
}

impl<'a> Iterator for RowTableReader<'a> {
    type Item = &'a Row;

    fn next(&mut self) -> Option<Self::Item> {
        let row = self.table.rows.get(self.next)?;
        self.next += 1;
        Some(row)
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        let remaining = self.remaining();
        (remaining, Some(remaining))
    }
}

impl std::iter::ExactSizeIterator for RowTableReader<'_> {}

/// Clones a slice of rows (branching copies in the flattener).
pub fn clone_rows(rows: &[Row]) -> Vec<Row> {
    rows.iter().map(clone_row).collect()
}
