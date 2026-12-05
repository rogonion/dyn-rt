//! fieldcolumns domain: the metadata model's fields as columns of a flat
//! table (port of go-metadatamodel/fieldcolumns core.go), REDONE around
//! `address::RowKey`: a column's identity is its RowKey string (`'1.Skills'@0`),
//! and the read order is a plain `Vec` of positions — no index indirection,
//! no reposition index bookkeeping.

use std::collections::HashMap;

use dyn_rt_reflect::EntityMap;

use crate::address::NodeId;

/// Where a column sits: the field's `address::RowKey` (the column identity)
/// plus the `group:path_key` template and separate-column bookkeeping used
/// for data-path computation.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FieldColumnPosition {
    /// The column's RowKey string (e.g. `'1.Skills'@0`, `'4.latitude'='3.Coords'@0`) —
    /// the key in [`ColumnFields::fields`] and the identity in [`ColumnFields::order`].
    pub row_key: String,
    /// The field/group's tree id (the RowKey's tree part).
    pub node: NodeId,
    /// The field's `group:path_key` template.
    pub path_key: String,
    /// Some(i): this column is value index `i` of a field expanded into
    /// separate columns (`view:values_in_separate_columns`).
    pub field_header_index: Option<usize>,
    /// Some(..): this column is a sub-field of a 1-depth group expanded into
    /// separate columns.
    pub group: Option<GroupColumnRef>,
    /// `view:position_before`: insert before the destination instead of after
    /// (reposition instruction only).
    pub position_before: bool,
}

/// The enclosing group of a group-separate-columns leaf.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GroupColumnRef {
    /// The group's tree id.
    pub node: NodeId,
    /// The group's `group:path_key` template (parent path).
    pub path_key: String,
    /// The group's header index (which value instance this column shows).
    pub header_index: usize,
    /// The sub-field's key within the group.
    pub field_key_suffix: String,
}

impl FieldColumnPosition {
    /// The key identifying this column in [`ColumnFields::fields`]: the RowKey.
    pub fn column_key(&self) -> String {
        self.row_key.clone()
    }

    pub fn field_in_separate_columns(&self) -> bool {
        self.field_header_index.is_some()
    }

    pub fn group_in_separate_columns(&self) -> bool {
        self.group.is_some()
    }
}

/// One extracted column: the field's props (deep-copied and merged with any
/// matched parent props) plus bookkeeping.
#[derive(Debug, Clone)]
pub struct ColumnField {
    /// The field/group props object (owned copy — the model is not mutated).
    pub props: EntityMap,
    /// The converter reference matched for the field's data path, when an
    /// extraction schema runtime was provided (from its converter registry).
    pub converter: Option<EntityMap>,
    /// The validator reference matched for the field's data path, when an
    /// extraction schema runtime was provided (from its validator registry).
    pub validator: Option<EntityMap>,
    /// Set by [`ColumnFields::skip`].
    pub skip: bool,
}

/// A reposition instruction (from `view:column_position`): move the column
/// `moved_row_key` before/after the column whose `group:path_key` is
/// `destination_path_key`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ColumnMove {
    pub moved_row_key: String,
    pub destination_path_key: String,
    pub before: bool,
}

/// The extraction result: fields as columns in a flat table. The store
/// (`fields`) is keyed by RowKey; the read order (`order`) is a separate vec
/// of positions — ordering never touches the store.
#[derive(Debug, Clone, Default)]
pub struct ColumnFields {
    /// RowKey → column.
    pub fields: HashMap<String, ColumnField>,
    /// Read order of the columns (positions, incl. separate-column expansion).
    pub order: Vec<FieldColumnPosition>,
    /// Pending reposition instructions (applied by [`ColumnFields::reposition`]).
    pending: Vec<ColumnMove>,
}

impl ColumnFields {
    /// Looks a column up by its RowKey.
    pub fn get_by_key(&self, row_key: &str) -> Option<&ColumnField> {
        self.fields.get(row_key)
    }

    /// The unskipped columns in read order.
    pub fn columns(&self) -> Vec<&FieldColumnPosition> {
        self.order
            .iter()
            .filter(|position| {
                self.fields
                    .get(&position.row_key)
                    .is_none_or(|field| !field.skip)
            })
            .collect()
    }

    /// Records a reposition instruction (applied by [`ColumnFields::reposition`]).
    pub fn push_move(&mut self, mv: ColumnMove) {
        self.pending.push(mv);
    }

    /// Applies the recorded reposition instructions to `order`: each move is a
    /// plain remove+insert of positions in the vec — no index bookkeeping.
    pub fn reposition(&mut self) {
        let pending = std::mem::take(&mut self.pending);
        for mv in pending {
            let Some(destination) = self
                .order
                .iter()
                .position(|p| p.path_key == mv.destination_path_key)
            else {
                continue;
            };
            let Some(source) = self
                .order
                .iter()
                .position(|p| p.row_key == mv.moved_row_key)
            else {
                continue;
            };
            let destination = if mv.before || destination >= self.order.len() - 1 {
                destination
            } else {
                destination + 1
            };
            if destination != source {
                let position = self.order.remove(source);
                self.order
                    .insert(destination.min(self.order.len()), position);
            }
        }
    }
}
