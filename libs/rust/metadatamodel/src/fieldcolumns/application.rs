//! fieldcolumns application: extract the metadata model's fields as flat
//! table columns (port of go-metadatamodel/fieldcolumns extraction.go), plus
//! the skip operation (column_fields.go).
//!
//! REDONE around `address::NodeId`/`RowKey`: extraction threads the tree id
//! from the root (`0.$`), and every column's identity is its RowKey string.
//! Walk order is `group:read_order_of_fields` (default: the fields object's
//! key order — Rust refinement, go errors when the prop is absent). A group
//! is recursed into, unless `extract:as_single_field` is set or it expands
//! into separate columns (`view:values_in_separate_columns` with
//! `view:max_values_in_separate_columns` > 0 and no nested groups). A field
//! with that view prop expands into one column per value index.

use std::rc::Rc;

use dyn_rt_jsonpath::{RegexPathTokenizer, parse_path};
use dyn_rt_reflect::{EntityMap, Reflect, box_reflect};
use dyn_rt_schema::SchemaRuntime;

use super::domain::{ColumnField, ColumnFields, ColumnMove, FieldColumnPosition, GroupColumnRef};
use crate::address::{NodeId, RowKey};
use crate::core::application::{
    cardinality_of, contains_nested_groups, data_path, fields_of, is_group, merge_props, name_of,
    path_key_of, prop, props_of, read_order_of, set_prop, validate_model,
};
use crate::core::domain::{Cardinality, FIELDS_KEY, MetadataModel, props};
use crate::error::MetadatamodelError;

// ---------------------------------------------------------------------------
// property matching (go's FieldGroupPropertiesMatch, DeepEqual semantics)
// ---------------------------------------------------------------------------

/// A set of property entries that must all be present and deep-equal for a
/// match. `matching_props` returns the matched subset (merged into nested
/// fields by the extraction).
#[derive(Default)]
pub struct PropMatch {
    pub entries: Vec<(String, Box<dyn Reflect>)>,
}

impl Clone for PropMatch {
    fn clone(&self) -> Self {
        PropMatch {
            entries: self
                .entries
                .iter()
                .map(|(key, value)| (key.clone(), value.reflect_clone()))
                .collect(),
        }
    }
}

impl std::fmt::Debug for PropMatch {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_list()
            .entries(
                self.entries
                    .iter()
                    .map(|(key, value)| (key.as_str(), value.reflect_type_name())),
            )
            .finish()
    }
}

impl PropMatch {
    pub fn is_valid(&self) -> bool {
        !self.entries.is_empty()
    }

    /// Whether every entry is present in `props` and deep-equal.
    pub fn first_match(&self, props: &EntityMap) -> bool {
        self.entries.iter().all(|(key, expected)| {
            prop(props, key)
                .is_some_and(|got| dyn_rt_manipulation::are_equal(got, expected.as_ref()))
        })
    }

    /// The subset of `self.entries` present and equal in `props`.
    pub fn matching_props(&self, props: &EntityMap) -> EntityMap {
        let mut out = EntityMap::new();
        for (key, expected) in &self.entries {
            if prop(props, key)
                .is_some_and(|got| dyn_rt_manipulation::are_equal(got, expected.as_ref()))
            {
                out.insert(key, expected.reflect_clone());
            }
        }
        out
    }
}

// ---------------------------------------------------------------------------
// extraction
// ---------------------------------------------------------------------------

/// Options for [`extract`].
#[derive(Clone, Default)]
pub struct ExtractOptions {
    /// The schema runtime whose registries are consulted per field: each
    /// column carries the converter/validator reference matched at its data
    /// path (closest path match in the respective registry).
    pub runtime: Option<Rc<dyn SchemaRuntime>>,
    /// When valid, matching fields/groups get the match merged into their
    /// nested fields (go's skip/add propagation).
    pub skip: Option<PropMatch>,
    pub add: Option<PropMatch>,
}

impl std::fmt::Debug for ExtractOptions {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ExtractOptions")
            .field(
                "runtime",
                &self.runtime.as_ref().map(|_| "<dyn SchemaRuntime>"),
            )
            .field("skip", &self.skip)
            .field("add", &self.add)
            .finish()
    }
}

/// Extracts the model's fields as columns, keyed by RowKey. `model` is the
/// root group's props object. `view:column_position` instructions are recorded
/// as pending moves — apply them with [`ColumnFields::reposition`].
pub fn extract(
    model: &MetadataModel,
    options: &ExtractOptions,
) -> Result<ColumnFields, MetadatamodelError> {
    validate_model(model)?;
    let mut out = ColumnFields::default();
    let mut matching = EntityMap::new();
    recursive_extract(model, &NodeId::root(), &mut matching, &mut out, options)?;
    // recorded view:column_position moves stay pending until `reposition`
    Ok(out)
}

/// Builds the RowKey of a plain field column at `node`.
pub fn field_row_key(node: &NodeId) -> String {
    RowKey::new(node.clone()).to_string()
}

/// Builds the RowKey of a separate-columns field column (header index `i`).
pub fn field_separate_row_key(node: &NodeId, column_index: usize) -> String {
    RowKey::with_field_index(node.clone(), column_index as u64).to_string()
}

/// Builds the RowKey of a group-separate-columns leaf: the sub-field's node
/// with the enclosing group (innermost) as the group chain.
pub fn group_leaf_row_key(group_node: &NodeId, column_index: usize, field_node: &NodeId) -> String {
    RowKey {
        id: field_node.clone(),
        field_index: None,
        groups: vec![(group_node.clone(), column_index as u64)],
    }
    .to_string()
}

fn recursive_extract(
    group: &MetadataModel,
    node: &NodeId,
    matching: &mut EntityMap,
    out: &mut ColumnFields,
    options: &ExtractOptions,
) -> Result<(), MetadatamodelError> {
    let fields = fields_of(group)?;
    let read_order = read_order_of(group)?;

    for key_suffix in &read_order {
        let entry = fields
            .get(key_suffix)
            .ok_or_else(|| MetadatamodelError::InvalidModel {
                message: format!("field {key_suffix:?} not found in {FIELDS_KEY}"),
            })?;
        let fg_props = props_of(entry)?;
        let child_node = NodeId::new(key_suffix, node.depth + 1);

        // merge skip/add matches into the inherited matching props
        let mut fg_matching = matching.clone();
        if let Some(skip) = &options.skip
            && skip.is_valid()
        {
            merge_props(&mut fg_matching, &skip.matching_props(fg_props));
        }
        if let Some(add) = &options.add
            && add.is_valid()
        {
            merge_props(&mut fg_matching, &add.matching_props(fg_props));
        }

        // position override from view:column_position, else inherited
        let position_override = extract_column_position(fg_props);

        let path_key = path_key_of(fg_props)?.to_string();

        if is_group(fg_props) {
            let as_single = prop(fg_props, props::EXTRACT_AS_SINGLE_FIELD)
                .and_then(|value| value.reflect_scalar_bool())
                .unwrap_or(false);
            let max_columns = max_flat_columns(fg_props)?;
            if !as_single && max_columns > 0 && !contains_nested_groups(fg_props)? {
                // group expanded into separate columns: each sub-field
                // becomes a column per value index
                extract_group_as_columns(
                    fg_props,
                    &child_node,
                    &path_key,
                    &fg_matching,
                    position_override.as_ref(),
                    out,
                    options,
                    max_columns,
                )?;
                continue;
            }

            // recurse into the group
            recursive_extract(fg_props, &child_node, &mut fg_matching, out, options)?;
            continue;
        }

        // plain field (or group as single field)
        let max_columns = max_flat_columns(fg_props)?;
        if max_columns > 0 {
            // field expanded into separate columns, one per value index
            for column_index in 0..max_columns as usize {
                let mut new_field = fg_props.clone();
                merge_props(&mut new_field, &fg_matching);
                add_flat_column_context(&mut new_field, column_index);
                let position = FieldColumnPosition {
                    row_key: field_separate_row_key(&child_node, column_index),
                    node: child_node.clone(),
                    path_key: path_key.clone(),
                    field_header_index: Some(column_index),
                    group: None,
                    position_before: false,
                };
                append_field(&new_field, &position, out, options)?;
                if let Some(override_pos) = &position_override {
                    record_move(out, override_pos);
                }
            }
            continue;
        }

        // plain field, single column
        let mut new_field = fg_props.clone();
        merge_props(&mut new_field, &fg_matching);
        let position = FieldColumnPosition {
            row_key: field_row_key(&child_node),
            node: child_node.clone(),
            path_key: path_key.clone(),
            field_header_index: None,
            group: None,
            position_before: false,
        };
        append_field(&new_field, &position, out, options)?;
        if let Some(override_pos) = &position_override {
            record_move(out, override_pos);
        }
    }

    Ok(())
}

/// Records a reposition instruction: the last appended column moves
/// before/after the `view:column_position` destination (identified by its
/// `group:path_key` template).
fn record_move(out: &mut ColumnFields, override_pos: &FieldColumnPosition) {
    let Some(last) = out.order.last() else {
        return;
    };
    out.push_move(ColumnMove {
        moved_row_key: last.row_key.clone(),
        destination_path_key: override_pos.path_key.clone(),
        before: override_pos.position_before,
    });
}

/// A non-nested group with separate columns: each sub-field becomes one
/// column per value index, keyed by the group-leaf RowKey.
#[allow(clippy::too_many_arguments)]
fn extract_group_as_columns(
    fg_props: &MetadataModel,
    group_node: &NodeId,
    path_key: &str,
    fg_matching: &EntityMap,
    position_override: Option<&FieldColumnPosition>,
    out: &mut ColumnFields,
    options: &ExtractOptions,
    max_columns: i64,
) -> Result<(), MetadatamodelError> {
    let nested_fields = fields_of(fg_props)?;
    let nested_order = read_order_of(fg_props)?;
    for column_index in 0..max_columns as usize {
        for nested_suffix in &nested_order {
            let nested_entry = nested_fields.get(nested_suffix).ok_or_else(|| {
                MetadatamodelError::InvalidModel {
                    message: format!("nested field {nested_suffix:?} not found"),
                }
            })?;
            let nested_props = props_of(nested_entry)?;
            let mut new_field = nested_props.clone();
            merge_props(&mut new_field, fg_matching);
            add_flat_column_context(&mut new_field, column_index);
            let nested_key = path_key_of(nested_props)?.to_string();
            let field_node = NodeId::new(nested_suffix, group_node.depth + 1);
            let position = FieldColumnPosition {
                row_key: group_leaf_row_key(group_node, column_index, &field_node),
                node: field_node,
                path_key: nested_key,
                field_header_index: None,
                group: Some(GroupColumnRef {
                    node: group_node.clone(),
                    path_key: path_key.to_string(),
                    header_index: column_index,
                    field_key_suffix: nested_suffix.clone(),
                }),
                position_before: false,
            };
            append_field(&new_field, &position, out, options)?;
            if let Some(override_pos) = position_override {
                record_move(out, override_pos);
            }
        }
    }
    Ok(())
}

/// Maximum number of separate columns for a field/group: the
/// `view:max_values_in_separate_columns` value when
/// `view:values_in_separate_columns` is true (groups containing nested
/// groups force -1), else -1. A `single` cardinality caps it at 1.
pub fn max_flat_columns(fg_props: &MetadataModel) -> Result<i64, MetadatamodelError> {
    let mut max_columns = -1i64;
    let in_separate = prop(fg_props, props::VIEW_VALUES_IN_SEPARATE_COLUMNS)
        .and_then(|value| value.reflect_scalar_bool())
        .unwrap_or(false);
    if in_separate {
        if is_group(fg_props) && contains_nested_groups(fg_props)? {
            return Ok(-1);
        }
        if let Some(value) = prop(fg_props, props::VIEW_MAX_VALUES_IN_SEPARATE_COLUMNS) {
            max_columns =
                value
                    .reflect_scalar_f64()
                    .ok_or_else(|| MetadatamodelError::InvalidModel {
                        message: format!(
                            "{:?} is not a number",
                            props::VIEW_MAX_VALUES_IN_SEPARATE_COLUMNS
                        ),
                    })? as i64;
        }
        if cardinality_of(fg_props) == Cardinality::Single && max_columns > 1 {
            max_columns = 1;
        }
    }
    Ok(max_columns)
}

/// Reads `view:column_position` (`{ group:path_key, view:position_before,
/// view:separate_columns_header_index }`).
fn extract_column_position(fg_props: &MetadataModel) -> Option<FieldColumnPosition> {
    let value = prop(fg_props, props::VIEW_COLUMN_POSITION)?;
    let obj = value.reflect_as_any().downcast_ref::<EntityMap>()?;
    let path_key = obj.get_str(props::GROUP_PATH_KEY)?.to_string();
    Some(FieldColumnPosition {
        path_key,
        position_before: obj
            .get(props::VIEW_POSITION_BEFORE)
            .and_then(|value| value.reflect_scalar_bool())
            .unwrap_or(false),
        ..Default::default()
    })
}

/// Stamps a separate-column field copy with its header index and name (go's
/// addFlatColumnContext): the `[*]` in the header format is replaced by the
/// 1-based column number, else `"<name> <n>"`.
fn add_flat_column_context(field: &mut EntityMap, column_index: usize) {
    // hoist the reads that need &field before the mutable insertions
    let header_format = field
        .get_str(props::VIEW_SEPARATE_COLUMNS_HEADER_FORMAT)
        .map(|s| s.to_string());
    let base_name = name_of(field, "");
    set_prop(
        field,
        props::VIEW_SEPARATE_COLUMNS_HEADER_INDEX,
        box_reflect(column_index as i64),
    );
    let new_name = match header_format {
        Some(format) if !format.is_empty() => {
            format.replace("[*]", &(column_index + 1).to_string())
        }
        _ => format!("{} {}", base_name, column_index + 1),
    };
    set_prop(field, props::GROUP_NAME, box_reflect(new_name));
}

fn append_field(
    field: &MetadataModel,
    position: &FieldColumnPosition,
    out: &mut ColumnFields,
    options: &ExtractOptions,
) -> Result<(), MetadatamodelError> {
    // per-column registry references: the converter/validator entries matched
    // at the field's data path in the extraction runtime's registries
    let (converter, validator) = match &options.runtime {
        Some(runtime) => {
            let parsed = (|| {
                let cardinality = cardinality_of(field);
                let template = path_key_of(field).ok()?;
                let path = data_path(template, &[], cardinality).ok()?;
                Some(parse_path(&RegexPathTokenizer, &path))
            })();
            match parsed {
                Some(segments) => (
                    runtime
                        .provider()
                        .converters()
                        .reference_at(&segments)
                        .map(|entry| entry.value.clone()),
                    runtime
                        .provider()
                        .validators()
                        .reference_at(&segments)
                        .map(|entry| entry.value.clone()),
                ),
                None => (None, None),
            }
        }
        None => (None, None),
    };
    let column = ColumnField {
        props: field.clone(),
        converter,
        validator,
        skip: false,
    };
    out.fields.insert(position.row_key.clone(), column);
    out.order.push(position.clone());
    Ok(())
}

// ---------------------------------------------------------------------------
// skip (column_fields.go)
// ---------------------------------------------------------------------------

impl ColumnFields {
    /// Marks columns to skip: a valid skip-match skips the column; a valid
    /// add-match keeps it only when it matches.
    pub fn skip(&mut self, skip: Option<&PropMatch>, add: Option<&PropMatch>) {
        for field in self.fields.values_mut() {
            field.skip = false;
            if let Some(skip) = skip.filter(|m| m.is_valid())
                && skip.first_match(&field.props)
            {
                field.skip = true;
            }
            if let Some(add) = add.filter(|m| m.is_valid())
                && !add.first_match(&field.props)
            {
                field.skip = true;
            }
        }
    }
}

// ---------------------------------------------------------------------------
// group column indexes (group_column_indexes.go) — used by flattener and
// unflattener to know which columns belong to each group
// ---------------------------------------------------------------------------

/// Fast lookup index identifying which columns to read at a group (go's
/// `GroupColumnIndexes`): indexes into the unskipped read order
/// ([`ColumnFields::columns`]).
#[derive(Debug, Clone, Default)]
pub struct GroupColumnIndexes {
    /// Primary key columns.
    pub primary: Vec<usize>,
    /// All columns of the group.
    pub all: Vec<usize>,
}

/// Retrieves the column indexes (primary and all) of `group` within
/// `column_fields` (go's `GroupsColumnsIndexesRetrieval.Get`).
pub fn group_column_indexes(
    column_fields: &ColumnFields,
    group: &MetadataModel,
) -> Result<GroupColumnIndexes, MetadatamodelError> {
    group_column_indexes_at(column_fields, group, &NodeId::root())
}

/// Same as [`group_column_indexes`], but for the group at tree position `node`
/// (used when recursing into nested groups, where the root id does not apply).
pub fn group_column_indexes_at(
    column_fields: &ColumnFields,
    group: &MetadataModel,
    node: &NodeId,
) -> Result<GroupColumnIndexes, MetadatamodelError> {
    // no validate_model here: this is also called on NESTED groups internally
    // (their depth is >= 1); the model was validated at `extract`
    let mut indexes = GroupColumnIndexes::default();
    collect_group_column_indexes(column_fields, group, node, true, false, &mut indexes)?;
    Ok(indexes)
}

/// The leaf positions a field (or group-as-separate-columns) contributes:
/// one per separate column when `max_flat_columns > 0`, else a single one.
fn leaf_positions(node: &NodeId, path_key: &str, max_columns: i64) -> Vec<FieldColumnPosition> {
    let mut positions = Vec::new();
    if max_columns > 0 {
        for column_index in 0..max_columns as usize {
            positions.push(FieldColumnPosition {
                row_key: field_separate_row_key(node, column_index),
                node: node.clone(),
                path_key: path_key.to_string(),
                field_header_index: Some(column_index),
                group: None,
                position_before: false,
            });
        }
    } else {
        positions.push(FieldColumnPosition {
            row_key: field_row_key(node),
            node: node.clone(),
            path_key: path_key.to_string(),
            field_header_index: None,
            group: None,
            position_before: false,
        });
    }
    positions
}

fn append_column_index(
    column_fields: &ColumnFields,
    position: &FieldColumnPosition,
    is_primary: bool,
    is_all: bool,
    indexes: &mut GroupColumnIndexes,
) -> Result<(), MetadatamodelError> {
    if column_fields.get_by_key(&position.row_key).is_none() {
        return Err(MetadatamodelError::InvalidModel {
            message: format!("column '{}' not found in column fields", position.row_key),
        });
    }
    let unskipped_index = column_fields
        .columns()
        .iter()
        .position(|p| p.row_key == position.row_key);
    if let Some(index) = unskipped_index {
        if is_all {
            indexes.all.push(index);
        }
        if is_primary {
            indexes.primary.push(index);
        }
    }
    Ok(())
}

fn collect_group_column_indexes(
    column_fields: &ColumnFields,
    group: &MetadataModel,
    node: &NodeId,
    is_all: bool,
    force_primary: bool,
    indexes: &mut GroupColumnIndexes,
) -> Result<(), MetadatamodelError> {
    let order = read_order_of(group)?;
    let fields = fields_of(group)?;

    for key in &order {
        let entry = fields
            .get(key)
            .ok_or_else(|| MetadatamodelError::InvalidModel {
                message: format!("field {key:?} not found in {FIELDS_KEY}[0]"),
            })?;
        let props = props_of(entry)?;
        let child_node = NodeId::new(key, node.depth + 1);
        let field_is_primary = force_primary
            || prop(props, props::GROUP_IS_PRIMARY_KEY)
                .and_then(|value| value.reflect_scalar_bool())
                .unwrap_or(false);
        let path_key = path_key_of(props)?.to_string();

        if is_group(props) {
            let as_single = prop(props, props::EXTRACT_AS_SINGLE_FIELD)
                .and_then(|value| value.reflect_scalar_bool())
                .unwrap_or(false);
            let max_columns = max_flat_columns(props)?;
            if !as_single && max_columns > 0 && !contains_nested_groups(props)? {
                // group-as-separate-columns: leaves per nested field per column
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
                            group: Some(GroupColumnRef {
                                node: child_node.clone(),
                                path_key: path_key.clone(),
                                header_index: column_index,
                                field_key_suffix: nested_suffix.clone(),
                            }),
                            position_before: false,
                        };
                        append_column_index(
                            column_fields,
                            &position,
                            field_is_primary,
                            true,
                            indexes,
                        )?;
                    }
                }
                continue;
            }
            if as_single {
                // processed as a plain field below
            } else {
                // nested group: contributes no columns itself; its primary
                // keys bubble up when the group is primary
                if field_is_primary {
                    collect_group_column_indexes(
                        column_fields,
                        props,
                        &child_node,
                        false,
                        true,
                        indexes,
                    )?;
                }
                continue;
            }
        }

        // plain field (or group as single field)
        let max_columns = max_flat_columns(props)?;
        for position in leaf_positions(&child_node, &path_key, max_columns) {
            append_column_index(column_fields, &position, field_is_primary, is_all, indexes)?;
        }
    }
    Ok(())
}
