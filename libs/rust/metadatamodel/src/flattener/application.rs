//! Flattener subdomain application use case (port of go-metadatamodel/flattener):
//! convert a deeply nested mix of collections (e.g. an array of objects)
//! into a 2D table, using the fieldcolumns extraction of the metadata model
//! for column order/skip, and optionally write the table to a destination
//! 2D collection (`write_to_destination`).

use std::future::Future;
use std::pin::Pin;

use dyn_rt_jsonpath::RecursiveDescentSegments;
use dyn_rt_manipulation::application::DynObject;
use dyn_rt_reflect::{Reflect, ReflectRef};

/// Boxed future: `recursive_convert` recurses over the conversion tree
/// (mirroring its structure), so the async fn is boxed (non-Send).
type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + 'a>>;

use super::domain::{ConversionNode, FlattenedRow, FlattenedTable};
use crate::address::NodeId;
use crate::core::application::{
    contains_nested_groups, data_path_model_aware, fields_of, is_group, parse_template,
    path_key_of, prop, props_of, read_order_of,
};
use crate::core::domain::{FIELDS_KEY, MetadataModel, props};
use crate::error::MetadatamodelError;
use crate::fieldcolumns::{
    ColumnFields, FieldColumnPosition, extract, field_row_key, field_separate_row_key,
    group_leaf_row_key, max_flat_columns,
};

/// Converts objects into a 2D table (go's `Flattener`).
pub struct Flattener<'a> {
    /// The metadata model describing the source data.
    pub model: &'a MetadataModel,
    /// Extracted (and repositioned) column fields driving column order/skip.
    pub column_fields: ColumnFields,
    tree: ConversionNode,
    result: FlattenedTable,
}

impl<'a> Flattener<'a> {
    /// Creates a flattener, extracting the default column fields from the
    /// model (go's `NewFlattener` + default extraction in `Flatten`).
    pub fn new(model: &'a MetadataModel) -> Result<Self, MetadatamodelError> {
        let column_fields = extract(model, &Default::default())?;
        Self::with_column_fields(model, column_fields)
    }

    /// Creates a flattener with caller-provided column fields (go's
    /// `WithColumnFields`).
    pub fn with_column_fields(
        model: &'a MetadataModel,
        mut column_fields: ColumnFields,
    ) -> Result<Self, MetadatamodelError> {
        column_fields.reposition();
        let tree = build_conversion_tree(model, "$", &NodeId::root(), &column_fields, true)?;
        Ok(Flattener {
            model,
            column_fields,
            tree,
            result: Vec::new(),
        })
    }

    /// The current flattened table (go's `GetResult`).
    pub fn result(&self) -> &FlattenedTable {
        &self.result
    }

    /// Clears the current result (go's `Reset`).
    pub fn reset(&mut self) {
        self.result = Vec::new();
    }

    /// Flattens `source` and appends the rows to the result. When the source
    /// root is a sequence, each element is flattened individually (go's
    /// `Flatten`).
    pub async fn flatten(&mut self, source: &DynObject<'_>) -> Result<(), MetadatamodelError> {
        let source: &dyn Reflect = source.source();
        if matches!(
            source.reflect_ref().kind(),
            dyn_rt_reflect::ReflectKind::Sequence
        ) {
            let sequence = match source.reflect_ref() {
                ReflectRef::Sequence(seq) => seq,
                _ => unreachable!(),
            };
            for index in 0..sequence.reflect_length() {
                let Some(element) = sequence.reflect_get(index) else {
                    continue;
                };
                let rows = Box::pin(recursive_convert(
                    &self.tree,
                    self.model,
                    element,
                    &[],
                    Vec::new(),
                ))
                .await?;
                self.result.extend(rows);
            }
        } else {
            let rows = Box::pin(recursive_convert(
                &self.tree,
                self.model,
                source,
                &[],
                Vec::new(),
            ))
            .await?;
            self.result.extend(rows);
        }
        Ok(())
    }

    /// Writes the current result to a destination 2D collection at
    /// `$[row][col]`, honoring the unskipped current column read order
    /// (go's `WriteToDestination`). The destination's attached schema (if
    /// any) guides coercion/creation.
    pub async fn write_to_destination(
        &self,
        destination: &mut DynObject<'_>,
    ) -> Result<(), MetadatamodelError> {
        // rows are in conversion-tree (extraction) order; the destination
        // columns follow the unskipped repositioned read order, so map each
        // destination column's RowKey back to its source position in the tree
        let mut leaf_keys: Vec<String> = Vec::new();
        collect_leaf_row_keys(&self.tree, &mut leaf_keys);
        let columns = self.column_fields.columns();
        for (row_index, row) in self.result.iter().enumerate() {
            for (dest_col, position) in columns.iter().enumerate() {
                let Some(source_col) = leaf_keys.iter().position(|key| key == &position.row_key)
                else {
                    return Err(MetadatamodelError::Flatten {
                        message: format!(
                            "column '{}' not found in the conversion tree (row {row_index})",
                            position.row_key
                        ),
                    });
                };
                let Some(source_col) = row.get(source_col) else {
                    return Err(MetadatamodelError::Flatten {
                        message: format!(
                            "source column index {source_col} out of bounds (row {row_index}, row length {})",
                            row.len()
                        ),
                    });
                };
                let target = parse_template(&format!("$[{row_index}][{dest_col}]"))?;
                destination
                    .set(&target, source_col.as_ref())
                    .await
                    .map_err(|err| MetadatamodelError::Manipulation {
                        message: format!("write failed at row {row_index} col {dest_col}: {err}"),
                    })?;
            }
        }
        Ok(())
    }
}

// ---------------------------------------------------------------------------
// conversion tree (go's recursiveInitRecursiveIndexTree)
// ---------------------------------------------------------------------------

/// Builds the conversion tree for `group` (root when `is_root`, at tree
/// position `node`). A group with no usable fields is an error at the root
/// and skipped when nested (go's `ErrNoGroupFields`).
fn build_conversion_tree(
    group: &MetadataModel,
    group_path_key: &str,
    node: &NodeId,
    column_fields: &ColumnFields,
    is_root: bool,
) -> Result<ConversionNode, MetadatamodelError> {
    let mut node_out = ConversionNode {
        position: FieldColumnPosition {
            row_key: crate::address::RowKey::new(node.clone()).to_string(),
            node: node.clone(),
            path_key: group_path_key.to_string(),
            ..Default::default()
        },
        children: Vec::new(),
    };

    let order = read_order_of(group)?;
    let fields = fields_of(group)?;

    for key in &order {
        let entry = fields
            .get(key)
            .ok_or_else(|| MetadatamodelError::InvalidModel {
                message: format!("field {key:?} not found in {FIELDS_KEY}[0]"),
            })?;
        let props = props_of(entry)?;
        let path_key = path_key_of(props)?.to_string();
        let child_node = NodeId::new(key, node.depth + 1);

        if is_group(props) {
            let as_single = prop(props, props::EXTRACT_AS_SINGLE_FIELD)
                .and_then(|value| value.reflect_scalar_bool())
                .unwrap_or(false);
            let max_columns = max_flat_columns(props)?;
            if !as_single && max_columns > 0 && !contains_nested_groups(props)? {
                // group-as-separate-columns: one leaf per nested field per column
                let nested_order = read_order_of(props)?;
                let nested_fields = fields_of(props)?;
                for column_index in 0..max_columns as usize {
                    for nested_suffix in &nested_order {
                        let nested_entry = nested_fields.get(nested_suffix).ok_or_else(|| {
                            MetadatamodelError::InvalidModel {
                                message: format!("nested field {nested_suffix:?} not found"),
                            }
                        })?;
                        let nested_key = path_key_of(props_of(nested_entry)?)?.to_string();
                        let field_node = NodeId::new(nested_suffix, child_node.depth + 1);
                        let position = FieldColumnPosition {
                            row_key: group_leaf_row_key(&child_node, column_index, &field_node),
                            node: field_node,
                            path_key: nested_key,
                            field_header_index: None,
                            group: Some(crate::fieldcolumns::GroupColumnRef {
                                node: child_node.clone(),
                                path_key: path_key.clone(),
                                header_index: column_index,
                                field_key_suffix: nested_suffix.clone(),
                            }),
                            position_before: false,
                        };
                        push_leaf(&mut node_out, position, column_fields);
                    }
                }
                continue;
            }

            // nested group: a child node with its own children
            match build_conversion_tree(props, &path_key, &child_node, column_fields, false) {
                Ok(child) => node_out.children.push(child),
                Err(err) if !is_root => {
                    // go's ErrNoGroupFields: skip empty nested groups
                    if !err.to_string().contains("no group fields") {
                        return Err(err);
                    }
                }
                Err(err) => return Err(err),
            }
            continue;
        }

        // plain field
        let max_columns = max_flat_columns(props)?;
        if max_columns > 0 {
            for column_index in 0..max_columns as usize {
                let position = FieldColumnPosition {
                    row_key: field_separate_row_key(&child_node, column_index),
                    node: child_node.clone(),
                    path_key: path_key.clone(),
                    field_header_index: Some(column_index),
                    group: None,
                    position_before: false,
                };
                push_leaf(&mut node_out, position, column_fields);
            }
        } else {
            let position = FieldColumnPosition {
                row_key: field_row_key(&child_node),
                node: child_node.clone(),
                path_key: path_key.clone(),
                field_header_index: None,
                group: None,
                position_before: false,
            };
            push_leaf(&mut node_out, position, column_fields);
        }
    }

    let node = node_out;

    if node.children.is_empty() {
        return Err(MetadatamodelError::Flatten {
            message: "no group fields to extract found".to_string(),
        });
    }
    Ok(node)
}

/// Adds a leaf child when the position maps to an unskipped column.
fn push_leaf(
    node: &mut ConversionNode,
    position: FieldColumnPosition,
    column_fields: &ColumnFields,
) {
    if let Some(field) = column_fields.get_by_key(&position.column_key())
        && !field.skip
    {
        node.children.push(ConversionNode {
            position,
            children: Vec::new(),
        });
    }
}

/// Collects the leaf RowKeys in tree traversal order — the source column order
/// of the rows `recursive_convert` produces.
fn collect_leaf_row_keys(node: &ConversionNode, out: &mut Vec<String>) {
    if node.children.is_empty() {
        out.push(node.position.row_key.clone());
        return;
    }
    for child in &node.children {
        collect_leaf_row_keys(child, out);
    }
}

// ---------------------------------------------------------------------------
// recursive convert (go's recursiveConvert)
// ---------------------------------------------------------------------------

/// The data path a leaf reads: `linear_indexes` address the enclosing group
/// arrays; separate-column leaves additionally index the field's own array
/// with their header index; plain leaves read the field's whole value.
/// Cardinality is model-aware: `single` fields/groups drop their `[*]`.
fn leaf_data_path(
    position: &FieldColumnPosition,
    model: &MetadataModel,
    linear_indexes: &[usize],
) -> Result<RecursiveDescentSegments, MetadatamodelError> {
    if position.group_in_separate_columns() {
        // parent group array indexed by the header index, then the bare suffix
        let group = position.group.as_ref().expect("group in separate columns");
        let mut indexes = linear_indexes.to_vec();
        indexes.push(group.header_index);
        let parent = data_path_model_aware(&group.path_key, model, &indexes, true)?;
        return parse_template(&format!("{parent}.{}", group.field_key_suffix));
    }
    if position.field_in_separate_columns() {
        // the field's own array indexed by the column header index
        let header_index = position.field_header_index.expect("field header index");
        let mut indexes = linear_indexes.to_vec();
        indexes.push(header_index);
        return parse_template(&data_path_model_aware(
            &position.path_key,
            model,
            &indexes,
            true,
        )?);
    }
    // plain leaf: read the whole value (last wildcard dropped)
    parse_template(&data_path_model_aware(
        &position.path_key,
        model,
        linear_indexes,
        false,
    )?)
}

/// The data path a group node branches on: the whole group value (last
/// wildcard dropped), with enclosing group arrays indexed.
fn group_data_path(
    group_template: &str,
    model: &MetadataModel,
    linear_indexes: &[usize],
) -> Result<RecursiveDescentSegments, MetadatamodelError> {
    parse_template(&data_path_model_aware(
        group_template,
        model,
        linear_indexes,
        false,
    )?)
}

/// Converts `source` into rows according to `node`, branching per array
/// element of nested groups (Cartesian product across group arrays).
fn recursive_convert<'a>(
    node: &'a ConversionNode,
    model: &'a MetadataModel,
    source: &'a dyn Reflect,
    linear_indexes: &'a [usize],
    incoming_rows: FlattenedTable,
) -> BoxFuture<'a, Result<FlattenedTable, MetadatamodelError>> {
    Box::pin(async move {
        let mut current_rows = incoming_rows;
        if current_rows.is_empty() {
            current_rows.push(Vec::new());
        }

        for child in &node.children {
            // resolve the child's own value at the current position
            let child_segments = if child.children.is_empty() {
                leaf_data_path(&child.position, model, linear_indexes)?
            } else {
                // group node: read the WHOLE group value (trailing [*] trimmed);
                // branching per array element happens below on the actual kind
                group_data_path(&child.position.path_key, model, linear_indexes)?
            };
            let source_obj = DynObject::read_only(source);
            let values = source_obj.get(&child_segments).map_err(|err| {
                MetadatamodelError::Manipulation {
                    message: err.to_string(),
                }
            })?;
            let field_data: Option<&dyn Reflect> = values.first().copied();

            if !child.children.is_empty() {
                // nested group: branch per array element
                let is_sequence = field_data
                    .map(|v| {
                        matches!(
                            v.reflect_ref().kind(),
                            dyn_rt_reflect::ReflectKind::Sequence
                        )
                    })
                    .unwrap_or(false);
                if is_sequence {
                    let sequence = match field_data.unwrap().reflect_ref() {
                        ReflectRef::Sequence(seq) => seq,
                        _ => unreachable!(),
                    };
                    let mut collected: FlattenedTable = Vec::new();
                    for i in 0..sequence.reflect_length() {
                        let mut indexes = linear_indexes.to_vec();
                        indexes.push(i);
                        let branch_rows = Box::pin(recursive_convert(
                            child,
                            model,
                            source,
                            &indexes,
                            copy_table(&current_rows),
                        ))
                        .await?;
                        collected.extend(branch_rows);
                    }
                    current_rows = collected;
                } else {
                    let mut indexes = linear_indexes.to_vec();
                    indexes.push(0);
                    current_rows = Box::pin(recursive_convert(
                        child,
                        model,
                        source,
                        &indexes,
                        current_rows,
                    ))
                    .await?;
                }
                continue;
            }

            // leaf: append the cell to every current row
            let cell = cell_value(field_data);
            for row in &mut current_rows {
                row.push(cell.reflect_clone());
            }
        }

        Ok(current_rows)
    })
}

/// Normalizes a found value into a cell: the source value is CLONED as-is
/// (`reflect_clone` — any Reflect type, not just JSON-shaped ones); a missing
/// value becomes the empty-sequence placeholder (go's `getCellValueFromFieldData`
/// / `DefaultEmptyColumn`).
fn cell_value(field_data: Option<&dyn Reflect>) -> Box<dyn Reflect> {
    match field_data {
        None => Box::new(Vec::<Box<dyn Reflect>>::new()),
        Some(value) => value.reflect_clone(),
    }
}

/// Rows are cloned when branching (go's copyTable): each branch gets its own
/// copy so appending cells in one branch does not affect the others. Cells
/// are `Box<dyn Reflect>` (not `Clone`), so the clone is a structural
/// `reflect_clone` per cell.
pub fn copy_table(source: &FlattenedTable) -> FlattenedTable {
    source
        .iter()
        .map(|row| row.iter().map(|cell| cell.reflect_clone()).collect())
        .collect()
}

/// Re-exported row type alias for callers building tables by hand.
pub type Row = FlattenedRow;
