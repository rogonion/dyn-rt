//! `rows` subdomain domain: the row-map table — a 2D table whose rows are
//! maps keyed by column key (in the flattened view, the `address::RowKey`
//! string like `'2.Lat'='1.Geo'@0`), with the column read order held
//! separately in `RowTable::columns` so ordering never touches the store.

use std::collections::HashMap;

use dyn_rt_reflect::Reflect;

/// One row: column key → cell. Every cell is a cloned reflected value
/// (`Box<dyn Reflect>`) — any Reflect type, not just JSON-shaped ones; an
/// absent key is a missing value (the empty-sequence placeholder when
/// rendered positionally, see [`crate::rows::to_2d`]).
pub type Row = HashMap<String, Box<dyn Reflect>>;

/// One row of the positional 2D form (go's `FlattenedRow`): cells in column
/// order. Every cell is a cloned reflected source value (`Box<dyn Reflect>`)
/// — any Reflect type, not just JSON-shaped ones; a missing value is the
/// empty-sequence placeholder.
pub type FlattenedRow = Vec<Box<dyn Reflect>>;

/// The positional 2D form (go's `FlattenedTable`, CSV-like
/// `Vec<Vec<cell>>`) — what [`crate::rows::from_2d`] / [`crate::rows::to_2d`]
/// convert to/from the row-map [`RowTable`].
pub type FlattenedTable = Vec<FlattenedRow>;

/// A 2D table as ordered rows of key→cell maps. Acts as the sink for the
/// flattener and the staging ground for the unflattener — and as a generic
/// bridge for row streams (e.g. postgres rows → CSV).
pub struct RowTable {
    /// The column read order (RowKey strings in the flattened view). This is
    /// the ONLY ordering — `rows` are unordered maps.
    pub columns: Vec<String>,
    /// The rows.
    pub rows: Vec<Row>,
}

impl RowTable {
    pub fn new(columns: Vec<String>) -> Self {
        RowTable {
            columns,
            rows: Vec::new(),
        }
    }

    /// The position of `key` in the column read order.
    pub fn column_index(&self, key: &str) -> Option<usize> {
        self.columns.iter().position(|column| column == key)
    }

    /// Appends a row at the end (queue push / stack push). Cells keyed
    /// outside `columns` are kept in the row (the store is not limited to
    /// the read order).
    pub fn push_row(&mut self, row: Row) {
        self.rows.push(row);
    }

    /// Prepends a row at the front (stack push from the top).
    pub fn push_row_front(&mut self, row: Row) {
        self.rows.insert(0, row);
    }

    /// Inserts a row at `index` (clamped to the end when past it).
    pub fn insert_row_at(&mut self, index: usize, row: Row) {
        let index = index.min(self.rows.len());
        self.rows.insert(index, row);
    }

    /// Removes and returns the last row (queue pop / stack pop).
    pub fn pop_row(&mut self) -> Option<Row> {
        self.rows.pop()
    }

    /// Removes and returns the first row.
    pub fn pop_row_front(&mut self) -> Option<Row> {
        if self.rows.is_empty() {
            None
        } else {
            Some(self.rows.remove(0))
        }
    }

    /// Removes and returns the row at `index`.
    pub fn remove_row_at(&mut self, index: usize) -> Option<Row> {
        if index >= self.rows.len() {
            None
        } else {
            Some(self.rows.remove(index))
        }
    }

    /// Drains all rows (flush), leaving the table empty; the column read
    /// order is kept.
    pub fn flush_rows(&mut self) -> Vec<Row> {
        std::mem::take(&mut self.rows)
    }

    /// Reads one cell by column key.
    pub fn get_cell(&self, row_index: usize, column: &str) -> Option<&dyn Reflect> {
        self.rows
            .get(row_index)?
            .get(column)
            .map(|cell| cell.as_ref())
    }

    pub fn len(&self) -> usize {
        self.rows.len()
    }

    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    pub fn iter(&self) -> std::slice::Iter<'_, Row> {
        self.rows.iter()
    }
}

/// Structural clone of a row (cells are `Box<dyn Reflect>`, cloned via
/// `reflect_clone`).
pub fn clone_row(row: &Row) -> Row {
    row.iter()
        .map(|(key, cell)| (key.clone(), cell.reflect_clone()))
        .collect()
}

impl Clone for RowTable {
    fn clone(&self) -> Self {
        RowTable {
            columns: self.columns.clone(),
            rows: self.rows.iter().map(clone_row).collect(),
        }
    }
}

impl std::fmt::Debug for RowTable {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RowTable")
            .field("columns", &self.columns)
            .field(
                "rows",
                &self
                    .rows
                    .iter()
                    .map(|row| {
                        row.iter()
                            .map(|(key, cell)| (key.as_str(), cell.reflect_type_name()))
                            .collect::<Vec<_>>()
                    })
                    .collect::<Vec<_>>(),
            )
            .finish()
    }
}
