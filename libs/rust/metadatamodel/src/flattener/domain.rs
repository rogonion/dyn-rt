//! Flattener subdomain domain (port of go-metadatamodel/flattener): the
//! 2D table types and the conversion tree.

use crate::fieldcolumns::FieldColumnPosition;

// the positional 2D table types live in the `rows` subdomain (the flattener
// sinks into a row-map `rows::RowTable`; these are its positional form) —
// re-exported here for flattener callers
pub use crate::rows::{FlattenedRow, FlattenedTable};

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
