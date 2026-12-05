//! Flattener subdomain domain (port of go-metadatamodel/flattener): the
//! 2D table types and the conversion tree.

use dyn_rt_reflect::Reflect;

use crate::fieldcolumns::FieldColumnPosition;

/// A single row of a flattened table, positional form. Every cell is a
/// cloned reflected source value (`Box<dyn Reflect>`) — any Reflect type,
/// not just JSON-shaped ones; a missing value is the empty-sequence
/// placeholder (go's `FlattenedRow` / `DefaultEmptyColumn`).
pub type FlattenedRow = Vec<Box<dyn Reflect>>;

/// A 2D linear collection, positional form (go's `FlattenedTable`) — the
/// shape [`crate::rows::from_2d`] / [`crate::rows::to_2d`] convert to/from
/// the row-map [`crate::rows::RowTable`] the flattener now sinks into.
pub type FlattenedTable = crate::rows::Table2d;

/// A node of the conversion tree (go's `RecursiveIndexTree`): the column
/// position of a field, plus child nodes for a nested group.
#[derive(Debug, Clone)]
pub struct ConversionNode {
    /// The field/group this node reads. For a group node, `path_key` is the
    /// group's template; for a leaf, the field's (possibly separate-column)
    /// position.
    pub position: FieldColumnPosition,
    /// Child nodes when this node is a nested group.
    pub children: Vec<ConversionNode>,
}
