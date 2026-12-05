//! Unflattener subdomain application use case (port of
//! go-metadatamodel/unflattener): convert a 2D table back into a deeply
//! nested collection in a destination, grouping rows into instances by
//! signature (primary-key columns), and respecting field cardinality on
//! write (a `single` field's cell array is unwrapped; more than one value
//! errors unless [`SingleCellMode::TakeFirst`]).

use std::future::Future;
use std::pin::Pin;

use dyn_rt_jsonpath::{AccessStrategy, PathSegment, PathSelector, RecursiveDescentSegments};
use dyn_rt_manipulation::application::DynObject;
use dyn_rt_reflect::{Reflect, ReflectRef};

/// Boxed future: `recursive_convert` recurses over the group index tree
/// (mirroring its structure), so the async fn is boxed (non-Send).
type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + 'a>>;

use super::domain::{GroupCollection, GroupIndexNode, GroupIndexTree, Signature, SingleCellMode};
use crate::address::NodeId;
use crate::core::application::{
    cardinality_of, contains_nested_groups, data_path_model_aware, fields_of, is_group,
    parse_template, path_key_of, prop, props_of, read_order_of,
};
use crate::core::domain::{FIELDS_KEY, MetadataModel, props};
use crate::error::MetadatamodelError;
use crate::fieldcolumns::{
    ColumnFields, FieldColumnPosition, extract, group_column_indexes_at, max_flat_columns,
};
use crate::rows::{Row, RowTable};

/// Converts a 2D table into a nested collection written to `destination`
/// (go's `Unflattener`). The destination root is always a collection.
pub struct Unflattener<'a, 'd> {
    /// The metadata model describing the destination data.
    pub model: &'a MetadataModel,
    /// Extracted (and repositioned) column fields driving column order/skip.
    pub column_fields: ColumnFields,
    /// Where the reconstructed collection is written (a DynObject; attach a
    /// schema to it to guide set creation/coercion).
    pub destination: DynObject<'d>,
    /// How to handle a `single`-cardinality field whose cell has >1 values.
    pub single_cell_mode: SingleCellMode,
    tree: GroupIndexTree,
    index: GroupCollection,
}

impl<'a, 'd> Unflattener<'a, 'd> {
    /// Creates an unflattener, extracting the default column fields from the
    /// model (go's `NewUnflattener` + default extraction in `Unflatten`).
    pub fn new(
        model: &'a MetadataModel,
        destination: DynObject<'d>,
    ) -> Result<Self, MetadatamodelError> {
        let column_fields = extract(model, &Default::default())?;
        Self::with_column_fields(model, column_fields, destination)
    }

    /// Creates an unflattener with caller-provided column fields.
    pub fn with_column_fields(
        model: &'a MetadataModel,
        mut column_fields: ColumnFields,
        destination: DynObject<'d>,
    ) -> Result<Self, MetadatamodelError> {
        column_fields.reposition();
        let tree = build_group_index_tree(model, "$", &NodeId::root(), &column_fields)?;
        Ok(Unflattener {
            model,
            column_fields,
            destination,
            single_cell_mode: SingleCellMode::default(),
            tree,
            index: GroupCollection::default(),
        })
    }

    /// Processes every row of `table` into the destination (go's `Unflatten`).
    /// The table is a row-map [`RowTable`] (e.g. from the flattener, or staged
    /// via [`crate::rows::from_2d`]); cells are read by column key (RowKey).
    pub async fn unflatten(&mut self, table: &RowTable) -> Result<(), MetadatamodelError> {
        for row in &table.rows {
            Box::pin(recursive_convert(
                &self.tree,
                self.model,
                &self.column_fields,
                &mut self.destination,
                self.single_cell_mode,
                &mut self.index,
                &[],
                row,
            ))
            .await?;
        }
        Ok(())
    }
}

// ---------------------------------------------------------------------------
// group index tree (go's recursiveInitGroupIndexTree)
// ---------------------------------------------------------------------------

fn build_group_index_tree(
    group: &MetadataModel,
    group_path_key: &str,
    node: &NodeId,
    column_fields: &ColumnFields,
) -> Result<GroupIndexTree, MetadatamodelError> {
    let column_indexes = group_column_indexes_at(column_fields, group, node)?;
    let mut tree = GroupIndexTree {
        path_key: group_path_key.to_string(),
        suffix: String::new(),
        column_indexes,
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

        if is_group(props) {
            let as_single = prop(props, props::EXTRACT_AS_SINGLE_FIELD)
                .and_then(|value| value.reflect_scalar_bool())
                .unwrap_or(false);
            if as_single {
                continue; // processed as a plain field (its columns are already indexed)
            }
            let max_columns = max_flat_columns(props)?;
            if !contains_nested_groups(props)? && max_columns > 0 {
                // group-as-separate-columns: no child node (go skips it)
                continue;
            }
            let child_node = NodeId::new(key, node.depth + 1);
            match build_group_index_tree(props, &path_key, &child_node, column_fields) {
                Ok(mut child) => {
                    child.suffix = key.clone();
                    tree.children.push(child);
                }
                Err(err) => {
                    if !err.to_string().contains("no group fields") {
                        return Err(err);
                    }
                }
            }
        }
    }
    Ok(tree)
}

// ---------------------------------------------------------------------------
// recursive convert (go's recursiveConvert)
// ---------------------------------------------------------------------------

#[allow(clippy::too_many_arguments)]
fn recursive_convert<'a, 'd>(
    tree: &'a GroupIndexTree,
    model: &'a MetadataModel,
    column_fields: &'a ColumnFields,
    destination: &'a mut DynObject<'d>,
    single_cell_mode: SingleCellMode,
    parent_collection: &'a mut GroupCollection,
    linear_indexes: &'a [usize],
    row: &'a Row,
) -> BoxFuture<'a, Result<(), MetadatamodelError>> {
    Box::pin(async move {
        // 1. signature from primary key columns (else all columns), read by key
        let columns = column_fields.columns();
        let signature_keys: Vec<String> = {
            let indexes = if !tree.column_indexes.primary.is_empty() {
                &tree.column_indexes.primary
            } else {
                &tree.column_indexes.all
            };
            indexes
                .iter()
                .filter_map(|col_index| columns.get(*col_index).map(|p| p.row_key.clone()))
                .collect()
        };
        let signature = Signature::default().generate_signature(row, &signature_keys);

        // 2. get/create the instance
        let (instance_index, node) =
            parent_collection.get_or_create_instance(&signature, &tree.path_key);
        let mut current_path_indexes = linear_indexes.to_vec();
        current_path_indexes.push(instance_index);

        // 3. write this group's field columns (read by RowKey)
        for col_index in &tree.column_indexes.all {
            let Some(position) = column_fields.columns().get(*col_index).copied() else {
                continue;
            };
            let Some(cell) = row.get(&position.row_key) else {
                continue;
            };
            let cell: &dyn Reflect = cell.as_ref();
            if cell_is_empty(cell) {
                continue;
            }
            let Some(col_field) = column_fields.get_by_key(&position.row_key) else {
                continue;
            };

            let target = leaf_target_path(position, model, &current_path_indexes)?;
            let value_to_write = value_for_cell(cell, &col_field.props, single_cell_mode)?;
            let value_to_write: &dyn Reflect = value_to_write.as_ref();
            // `set` converts into the existing value, which appends to sequences;
            // a whole-field (key-terminal) write must replace, so zero the target
            // first (delete on a struct field zeroes it; indexed separate-column
            // slots already replace in place and are left alone).
            let key_terminal = target
                .0
                .last()
                .and_then(|group| group.0.last())
                .is_some_and(|segment| matches!(segment.selector, PathSelector::Key(_)));
            if key_terminal {
                let _ = destination.delete(&target);
            }
            destination
                .set(&target, value_to_write)
                .await
                .map_err(|err| MetadatamodelError::Manipulation {
                    message: format!("write field failed: {err}"),
                })?;
        }

        // 4. recurse into nested groups
        for child in &tree.children {
            let child_collection = node.get_or_create_group(&child.suffix);
            Box::pin(recursive_convert(
                child,
                model,
                column_fields,
                destination,
                single_cell_mode,
                child_collection,
                &current_path_indexes,
                row,
            ))
            .await?;
        }

        Ok(())
    })
}

/// The target path a cell is written to: the destination root is a
/// collection, so the first path index addresses the root entry; the rest
/// address the nested groups. Separate-column leaves additionally index the
/// field's own array with their header index.
fn leaf_target_path(
    position: &FieldColumnPosition,
    model: &MetadataModel,
    path_indexes: &[usize],
) -> Result<RecursiveDescentSegments, MetadatamodelError> {
    let Some((root_index, rest)) = path_indexes.split_first() else {
        return Err(MetadatamodelError::Unflatten {
            message: "no root instance index".to_string(),
        });
    };

    let mut indexes = rest.to_vec();
    let mut index_last = false;
    let mut group_ref = None;
    if position.group_in_separate_columns() {
        let group = position.group.clone().expect("group in separate columns");
        indexes.push(group.header_index);
        index_last = true;
        group_ref = Some(group);
    } else if position.field_in_separate_columns() {
        indexes.push(position.field_header_index.expect("field header index"));
        index_last = true;
    }

    let path = if let Some(group) = &group_ref {
        let parent = data_path_model_aware(&group.path_key, model, &indexes, true)?;
        format!("{parent}.{}", group.field_key_suffix)
    } else {
        data_path_model_aware(&position.path_key, model, &indexes, index_last)?
    };
    let mut segments = parse_template(&path)?;
    if let Some(first_group) = segments.0.first_mut() {
        first_group.0.insert(
            1,
            PathSegment {
                access_strategy: AccessStrategy::Positional,
                selector: PathSelector::Index(*root_index as isize),
            },
        );
    }
    Ok(segments)
}

/// Whether a cell carries no value: the empty-sequence placeholder the
/// flattener emits for a missing value (go's `DefaultEmptyColumn`), after
/// unwrapping indirections / `Some` payloads.
fn cell_is_empty(cell: &dyn Reflect) -> bool {
    let mut current = cell;
    while let Some(inner) = unwrap_ref(current) {
        current = inner;
    }
    matches!(current.reflect_ref(), ReflectRef::Sequence(seq) if seq.reflect_length() == 0)
}

/// Unwraps one level of indirection: the inner of `Box`/`Rc`/... , or the
/// payload of an `Option::Some`.
fn unwrap_ref(value: &dyn Reflect) -> Option<&dyn Reflect> {
    match value.reflect_ref() {
        ReflectRef::Indirection(indirection) => indirection.reflect_inner_ref(),
        ReflectRef::Enum(enumeration) if enumeration.reflect_active_variant() == "Some" => {
            enumeration.reflect_active_variant_payload()
        }
        _ => None,
    }
}

/// Applies cardinality to a cell before writing: a `single` field's cell
/// sequence is unwrapped (erroring on >1 values unless TakeFirst); an `array`
/// field's cell is written as-is. The cell is read as `&dyn Reflect` — the
/// manipulation `set` converts it into the field's element type via the
/// TypeInfo fallback when the concrete types differ.
fn value_for_cell(
    cell: &dyn Reflect,
    field_props: &MetadataModel,
    single_cell_mode: SingleCellMode,
) -> Result<Box<dyn Reflect>, MetadatamodelError> {
    let cardinality = cardinality_of(field_props);
    if cardinality == crate::core::domain::Cardinality::Single {
        match cell.reflect_ref() {
            ReflectRef::Sequence(seq) => match seq.reflect_length() {
                0 => Ok(Box::new(Vec::<Box<dyn Reflect>>::new())),
                1 => Ok(seq.reflect_get(0).expect("length checked").reflect_clone()),
                count => match single_cell_mode {
                    SingleCellMode::Error => Err(MetadatamodelError::Unflatten {
                        message: format!("single-cardinality field cell has {count} values"),
                    }),
                    SingleCellMode::TakeFirst => {
                        Ok(seq.reflect_get(0).expect("length checked").reflect_clone())
                    }
                },
            },
            _ => Ok(cell.reflect_clone()),
        }
    } else {
        Ok(cell.reflect_clone())
    }
}

/// Re-export so callers can name the node type.
pub type Node = GroupIndexNode;
