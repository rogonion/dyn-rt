//! Core application use cases (port of go-metadatamodel's `core`):
//! property getters over the JSON-like model, the templated `group:path_key`
//! post-processing (schema path vs data path), and the strict cardinality
//! check.
//!
//! Templates keep `[*]` all the way to the end (e.g.
//! `$['group:fields'][*]['Bio'][*]`): [`schema_path`] substitutes indices into
//! every wildcard to address the field/group props inside the model, and
//! [`data_path`] additionally strips the `group:fields[*]` structure segments
//! and resolves the remaining wildcards against the data to get the actual
//! path to data.

use dyn_rt_jsonpath::{
    AccessStrategy, PathSegment, PathSelector, RecursiveDescentSegment, RecursiveDescentSegments,
    RegexPathTokenizer, parse_path,
};
use dyn_rt_reflect::{EntityMap, Reflect, ReflectRef, box_reflect};

use super::domain::{Cardinality, FIELDS_KEY, MetadataModel, props};
use crate::error::MetadatamodelError;

// ---------------------------------------------------------------------------
// property getters
// ---------------------------------------------------------------------------

/// Reads property `key` from a field/group entity map (any reflected value —
/// scalar, entity map, sequence, or e.g. a hook reference with a real
/// function inside).
pub fn prop<'a>(field_group: &'a MetadataModel, key: &str) -> Option<&'a dyn Reflect> {
    field_group.get(key)
}

/// Reads property `key` as a string, when it is one.
pub fn prop_str<'a>(field_group: &'a MetadataModel, key: &str) -> Option<&'a str> {
    field_group.get_str(key)
}

/// The templated JSONPath of a field/group (`group:path_key`).
pub fn path_key_of(field_group: &MetadataModel) -> Result<&str, MetadatamodelError> {
    match field_group.get_str(props::GROUP_PATH_KEY) {
        Some(key) if !key.is_empty() => Ok(key),
        _ => Err(MetadatamodelError::MissingProperty {
            key: props::GROUP_PATH_KEY,
        }),
    }
}

/// Display name of a field/group: `group:name`, else the last template
/// segment, else `default` (go's GetFieldGroupName).
pub fn name_of(field_group: &MetadataModel, default: &str) -> String {
    if let Some(name) = field_group.get_str(props::GROUP_NAME)
        && !name.is_empty()
    {
        return name.to_string();
    }
    if let Ok(key) = path_key_of(field_group) {
        let segments = parse_path(&RegexPathTokenizer, key);
        if let Some(last_group) = segments.0.last()
            && let Some(last) = last_group.0.last()
            && let PathSelector::Key(key_name) = &last.selector
        {
            return key_name.clone();
        }
    }
    if default.is_empty() {
        return "#unnamed".to_string();
    }
    default.to_string()
}

/// Downcast a reflected value to an entity map, when it is one.
fn as_entity_map(value: &dyn Reflect) -> Option<&EntityMap> {
    value.reflect_as_any().downcast_ref::<EntityMap>()
}

/// The first element of a sequence value, when it is a non-empty sequence.
fn sequence_first(value: &dyn Reflect) -> Option<&dyn Reflect> {
    match value.reflect_ref() {
        ReflectRef::Sequence(sequence) => sequence.reflect_iter().next(),
        _ => None,
    }
}

/// The fields map of a group: `group:fields` is always an array whose first
/// element is the entity map mapping field-name → field/group.
pub fn fields_of(field_group: &MetadataModel) -> Result<&EntityMap, MetadatamodelError> {
    let fields = field_group
        .get(FIELDS_KEY)
        .ok_or_else(|| MetadatamodelError::InvalidModel {
            message: format!("group has no {FIELDS_KEY:?} array"),
        })?;
    let first = sequence_first(fields).ok_or_else(|| MetadatamodelError::InvalidModel {
        message: format!("{FIELDS_KEY:?} is not a non-empty array"),
    })?;
    as_entity_map(first).ok_or_else(|| MetadatamodelError::InvalidModel {
        message: format!("{FIELDS_KEY}[0] is not an entity map"),
    })
}

/// The props map of a field: the field entry is always an array whose first
/// element is the props entity map.
pub fn props_of(field: &dyn Reflect) -> Result<&EntityMap, MetadatamodelError> {
    let first = sequence_first(field).ok_or_else(|| MetadatamodelError::InvalidModel {
        message: "field entry is not a non-empty array of props".to_string(),
    })?;
    as_entity_map(first).ok_or_else(|| MetadatamodelError::InvalidModel {
        message: "field props array[0] is not an entity map".to_string(),
    })
}

/// Mutable variant of [`fields_of`] (the model tree is built from
/// `EntityMap`/`Vec<EntityMap>`, so the `group:fields` array downcasts).
pub fn fields_of_mut(
    field_group: &mut MetadataModel,
) -> Result<&mut EntityMap, MetadatamodelError> {
    let fields =
        field_group
            .get_mut(FIELDS_KEY)
            .ok_or_else(|| MetadatamodelError::InvalidModel {
                message: format!("group has no {FIELDS_KEY:?} array"),
            })?;
    let array = fields
        .reflect_as_any_mut()
        .downcast_mut::<Vec<EntityMap>>()
        .ok_or_else(|| MetadatamodelError::InvalidModel {
            message: format!("{FIELDS_KEY:?} is not an array"),
        })?;
    array
        .first_mut()
        .ok_or_else(|| MetadatamodelError::InvalidModel {
            message: format!("{FIELDS_KEY:?} array is empty"),
        })
}

/// Mutable variant of [`props_of`].
pub fn props_of_mut(field: &mut dyn Reflect) -> Result<&mut EntityMap, MetadatamodelError> {
    let array = field
        .reflect_as_any_mut()
        .downcast_mut::<Vec<EntityMap>>()
        .ok_or_else(|| MetadatamodelError::InvalidModel {
            message: "field entry is not an array of props".to_string(),
        })?;
    array
        .first_mut()
        .ok_or_else(|| MetadatamodelError::InvalidModel {
            message: "field props array is empty".to_string(),
        })
}

/// Declared cardinality of a field/group: `field:cardinality` or
/// `group:cardinality`, defaulting to [`Cardinality::Array`].
pub fn cardinality_of(field_group: &MetadataModel) -> Cardinality {
    for key in [props::FIELD_CARDINALITY, props::GROUP_CARDINALITY] {
        if let Some(value) = field_group.get_str(key)
            && let Some(cardinality) = Cardinality::parse(value)
        {
            return cardinality;
        }
    }
    Cardinality::default()
}

/// The node's depth in the metadata model tree (`group:depth`, root group =
/// `0`). Mandatory: a missing or non-integer value is an error.
pub fn depth_of(field_group: &MetadataModel) -> Result<i64, MetadatamodelError> {
    let value = field_group
        .get(props::GROUP_DEPTH)
        .ok_or(MetadatamodelError::MissingProperty {
            key: props::GROUP_DEPTH,
        })?;
    value
        .reflect_scalar_i64()
        .ok_or_else(|| MetadatamodelError::InvalidModel {
            message: format!("{:?} is not an integer depth", props::GROUP_DEPTH),
        })
}

/// Stamps the mandatory `group:depth` on every group/field of the model tree
/// (root = `0`, direct fields/groups = `1`, …) — the auto depth record.
/// Existing values are overwritten.
pub fn assign_depths(model: &mut MetadataModel) -> Result<(), MetadatamodelError> {
    assign_depths_at(model, 0)
}

/// Validates the mandatory `group:depth` record over the whole model tree:
/// every group/field (root included) must carry the CORRECT depth (root =
/// `0`). Called at every subdomain entry point that receives a model — a
/// missing or wrong depth is an error, never silently recomputed.
pub fn validate_depths(model: &MetadataModel) -> Result<(), MetadatamodelError> {
    validate_depths_at(model, 0, "$")
}

/// Entry-point gate over a whole model: the mandatory `group:depth` record
/// AND the canonical structural `group:path_key` templates (see
/// [`validate_path_keys`]). Called at every subdomain entry point that
/// receives a model.
pub fn validate_model(model: &MetadataModel) -> Result<(), MetadatamodelError> {
    validate_depths(model)?;
    validate_path_keys(model)
}

/// Validates that every node's `group:path_key` is the CANONICAL structural
/// template for its position in the model tree: root is `$`, and each child
/// is `parent['group:fields'][*]['<name>'][*]` — name segments in BRACKET form
/// (so keys of any shape work) and the `[*]` running all the way to the end,
/// e.g. `$['group:fields'][*]['Details'][*]['group:fields'][*]['Bio'][*]`.
/// (Recommendation, not a rule: alphanumeric keys, since they also map to
/// native struct fields.) Short data-path forms (`$.Details[*].Bio[*]`) are
/// invalid at the model schema level: they do not address the model structure
/// (`data_path` post-processing produces those, not the stored template).
pub fn validate_path_keys(model: &MetadataModel) -> Result<(), MetadatamodelError> {
    validate_path_keys_at(model, "$", "$")
}

fn validate_path_keys_at(
    group: &MetadataModel,
    expected_template: &str,
    path: &str,
) -> Result<(), MetadatamodelError> {
    let actual = path_key_of(group)?;
    if actual != expected_template {
        return Err(MetadatamodelError::InvalidModel {
            message: format!(
                "{path}: {:?} is {actual:?}, not the canonical structural template {expected_template:?}",
                props::GROUP_PATH_KEY
            ),
        });
    }
    if !is_group(group) {
        return Ok(());
    }
    let fields = fields_of(group)?;
    for (key, entry) in fields.iter() {
        let field_props = props_of(entry)?;
        let child_template = format!("{expected_template}['group:fields'][*]['{key}'][*]");
        validate_path_keys_at(field_props, &child_template, &format!("{path}.{key}"))?;
    }
    Ok(())
}

fn validate_depths_at(
    group: &MetadataModel,
    depth: i64,
    path: &str,
) -> Result<(), MetadatamodelError> {
    let stamped = depth_of(group).map_err(|err| match err {
        MetadatamodelError::MissingProperty { .. } => MetadatamodelError::InvalidModel {
            message: format!("{path}: missing mandatory {:?}", props::GROUP_DEPTH),
        },
        other => other,
    })?;
    if stamped != depth {
        return Err(MetadatamodelError::InvalidModel {
            message: format!(
                "{path}: {:?} is {stamped}, expected {depth}",
                props::GROUP_DEPTH
            ),
        });
    }
    if !is_group(group) {
        return Ok(()); // leaf field: depth checked, no children
    }
    let fields = fields_of(group)?;
    for (key, entry) in fields.iter() {
        let field_props = props_of(entry)?;
        validate_depths_at(field_props, depth + 1, &format!("{path}.{key}"))?;
    }
    Ok(())
}

fn assign_depths_at(group: &mut MetadataModel, depth: i64) -> Result<(), MetadatamodelError> {
    set_prop(group, props::GROUP_DEPTH, box_reflect(depth));
    if !is_group(group) {
        return Ok(()); // leaf field: depth stamped, no children
    }
    let keys: Vec<String> = {
        let fields = fields_of_mut(group)?;
        fields.iter().map(|(key, _)| key.to_string()).collect()
    };
    for key in keys {
        let entry = fields_of_mut(group)?.get_mut(&key).ok_or_else(|| {
            MetadatamodelError::InvalidModel {
                message: format!("field {key:?} disappeared during depth assignment"),
            }
        })?;
        let field_props = props_of_mut(entry)?;
        assign_depths_at(field_props, depth + 1)?;
    }
    Ok(())
}

/// Strict cardinality check: the value's shape must match the declaration —
/// `array` requires a sequence, `single` requires a non-sequence. No
/// dynamic exceptions.
pub fn check_value_cardinality(
    value: &dyn Reflect,
    cardinality: Cardinality,
) -> Result<(), MetadatamodelError> {
    // unwrap indirections so Box<Vec<_>>/Some<[...]> count by their inner
    let mut current = value;
    while let Some(inner) = unwrap_ref(current) {
        current = inner;
    }
    let is_sequence = matches!(current.reflect_ref(), ReflectRef::Sequence(_));
    match (cardinality, is_sequence) {
        (Cardinality::Array, true) | (Cardinality::Single, false) => Ok(()),
        (Cardinality::Array, false) => Err(MetadatamodelError::CardinalityViolation {
            message: format!(
                "declared 'array' but value is {} (single)",
                current.reflect_type_name()
            ),
        }),
        (Cardinality::Single, true) => Err(MetadatamodelError::CardinalityViolation {
            message: format!(
                "declared 'single' but value is a sequence ({})",
                current.reflect_type_name()
            ),
        }),
    }
}

/// Whether a field/group props object is a group (has a `group:fields`
/// array). go's IsFieldAGroup additionally requires read order; here the
/// fields array alone decides, and read order defaults to the fields' key
/// order (see [`read_order_of`]).
pub fn is_group(field_group: &MetadataModel) -> bool {
    field_group
        .get(FIELDS_KEY)
        .is_some_and(|fields| matches!(fields.reflect_ref(), ReflectRef::Sequence(seq) if seq.reflect_length() > 0))
}

/// The read order of a group's fields: `group:read_order_of_fields` when
/// present, else the `group:fields[0]` map's key order (Rust refinement —
/// go errors when the property is absent).
pub fn read_order_of(field_group: &MetadataModel) -> Result<Vec<String>, MetadatamodelError> {
    if let Some(order) = field_group.get(props::GROUP_READ_ORDER_OF_FIELDS) {
        let ReflectRef::Sequence(sequence) = order.reflect_ref() else {
            return Err(MetadatamodelError::InvalidModel {
                message: format!("{:?} is not an array", props::GROUP_READ_ORDER_OF_FIELDS),
            });
        };
        let mut out = Vec::new();
        for entry in sequence.reflect_iter() {
            let key =
                entry
                    .reflect_scalar_string()
                    .ok_or_else(|| MetadatamodelError::InvalidModel {
                        message: format!(
                            "{:?} entry is not a string",
                            props::GROUP_READ_ORDER_OF_FIELDS
                        ),
                    })?;
            out.push(key);
        }
        return Ok(out);
    }
    let fields = fields_of(field_group)?;
    Ok(fields.iter().map(|(key, _)| key.to_string()).collect())
}

/// Whether any of the group's fields is itself a group (go's
/// DoesFieldGroupFieldsContainNestedGroupFields).
pub fn contains_nested_groups(field_group: &MetadataModel) -> Result<bool, MetadatamodelError> {
    let fields = fields_of(field_group)?;
    for (_, entry) in fields.iter() {
        if let Ok(props) = props_of(entry)
            && is_group(props)
        {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Sets property `key` on a props map, replacing any existing entry (order
/// preserved).
pub fn set_prop(object: &mut EntityMap, key: &str, value: Box<dyn Reflect>) {
    object.insert(key, value);
}

/// Merges `from`'s properties into `into` (right wins, insertion order kept).
/// go's MergeRightJsonObjectIntoLeft.
pub fn merge_props(into: &mut EntityMap, from: &EntityMap) {
    for (key, value) in from.iter() {
        into.insert(key, value.reflect_clone());
    }
}

fn unwrap_ref(value: &dyn Reflect) -> Option<&dyn Reflect> {
    match value.reflect_ref() {
        ReflectRef::Indirection(indirection) => indirection.reflect_inner_ref(),
        ReflectRef::Enum(enumeration) if enumeration.reflect_active_variant() == "Some" => {
            enumeration.reflect_active_variant_payload()
        }
        _ => None,
    }
}

// ---------------------------------------------------------------------------
// templated group:path_key post-processing
// ---------------------------------------------------------------------------

/// Parses a `group:path_key` template into segments.
pub fn parse_template(template: &str) -> Result<RecursiveDescentSegments, MetadatamodelError> {
    let segments = parse_path(&RegexPathTokenizer, template);
    if segments.0.is_empty() || segments.0.iter().all(|g| g.0.is_empty()) {
        return Err(MetadatamodelError::PathTemplateInvalid {
            message: format!("template {template:?} parsed to no segments"),
        });
    }
    Ok(segments)
}

/// Schema path: the template with every `[*]` wildcard replaced, in order,
/// by the given indices — the actual path to the field/group props inside
/// the metadata model. Missing indices default to 0 (go behavior).
pub fn schema_path(template: &str, indices: &[usize]) -> Result<String, MetadatamodelError> {
    let segments = parse_template(template)?;
    let mut indices = indices.iter();
    let mut out = RecursiveDescentSegments(Vec::with_capacity(segments.0.len()));
    for group in &segments.0 {
        let mut new_group = RecursiveDescentSegment(Vec::with_capacity(group.0.len()));
        for segment in &group.0 {
            let selector = match &segment.selector {
                PathSelector::Wildcard => {
                    // go behavior: missing indices default to 0
                    let index = indices.next().copied().unwrap_or(0);
                    PathSelector::Index(index as isize)
                }
                other => other.clone(),
            };
            new_group.0.push(PathSegment {
                access_strategy: AccessStrategy::Mixed,
                selector,
            });
        }
        out.0.push(new_group);
    }
    Ok(out.to_string())
}

/// Data path: post-processes the template into the actual path to DATA.
///
/// Every structural `group:fields[*]` (key + following wildcard) segment is
/// removed; each remaining `[*]` is replaced in order by the given indices.
/// When `cardinality` is [`Cardinality::Single`], a trailing `[*]` is
/// trimmed instead of indexed (single values have no index). Missing indices
/// default to 0 (go behavior).
pub fn data_path(
    template: &str,
    indices: &[usize],
    cardinality: Cardinality,
) -> Result<String, MetadatamodelError> {
    let segments = parse_template(template)?;
    let mut indices = indices.iter();
    let last_group_len = segments.0.last().map_or(0, |g| g.0.len());

    let mut out_groups: Vec<RecursiveDescentSegment> = Vec::new();
    for (group_index, group) in segments.0.iter().enumerate() {
        let mut new_group = RecursiveDescentSegment(Vec::new());
        let mut skip_next_wildcard = false;
        for (position, segment) in group.0.iter().enumerate() {
            if skip_next_wildcard {
                // the [*] belonging to a group:fields key: drop it too
                skip_next_wildcard = false;
                if matches!(segment.selector, PathSelector::Wildcard) {
                    continue;
                }
            }
            match &segment.selector {
                PathSelector::Key(key) if key == FIELDS_KEY => {
                    // structural schema segment: drop it and its wildcard
                    skip_next_wildcard = true;
                }
                PathSelector::Wildcard => {
                    let is_trailing_wildcard =
                        group_index == segments.0.len() - 1 && position == last_group_len - 1;
                    if is_trailing_wildcard && cardinality == Cardinality::Single {
                        continue; // single values have no index: trim the [*]
                    }
                    // go behavior: missing indices default to 0
                    let index = indices.next().copied().unwrap_or(0);
                    new_group.0.push(PathSegment {
                        access_strategy: AccessStrategy::Positional,
                        selector: PathSelector::Index(index as isize),
                    });
                }
                other => {
                    new_group.0.push(PathSegment {
                        access_strategy: other_strategy(other),
                        selector: other.clone(),
                    });
                }
            }
        }
        out_groups.push(new_group);
    }

    // drop groups left empty by the group:fields removal
    out_groups.retain(|g| !g.0.is_empty());
    if out_groups.is_empty() {
        return Ok("$".to_string());
    }
    Ok(RecursiveDescentSegments(out_groups).to_string())
}

/// Model-aware data path: walks the template together with the model, so
/// each field/group's DECLARED cardinality decides whether its `[*]` is
/// replaced by the next index (`array`, the default) or dropped (`single`).
/// `index_last_wildcard` controls the trailing wildcard (the leaf field's
/// own value index): `false` reads the whole value (used by the flattener
/// and unflattener for cell/group reads).
pub fn data_path_model_aware(
    template: &str,
    model: &MetadataModel,
    indices: &[usize],
    index_last_wildcard: bool,
) -> Result<String, MetadatamodelError> {
    let segments = parse_template(template)?;
    let flat: Vec<&PathSelector> = segments
        .0
        .iter()
        .flat_map(|g| g.0.iter().map(|s| &s.selector))
        .collect();
    let total = flat.len();

    let mut out_group = RecursiveDescentSegment(Vec::new());
    let mut indices = indices.iter();
    let mut current_group = model;
    let mut i = 0usize;
    while i < total {
        match flat[i] {
            PathSelector::Root => {
                out_group.0.push(PathSegment {
                    access_strategy: AccessStrategy::Mixed,
                    selector: PathSelector::Root,
                });
                i += 1;
            }
            PathSelector::Key(key) if key == FIELDS_KEY => {
                // structural schema segment: drop it and its wildcard
                if i + 1 < total && matches!(flat[i + 1], PathSelector::Wildcard) {
                    i += 2;
                } else {
                    i += 1;
                }
            }
            PathSelector::Key(key) => {
                // find the field/group in the current group to learn its cardinality
                let entry = fields_of(current_group)?.get(key);
                let props = match entry {
                    Some(entry) => props_of(entry)?,
                    None => {
                        // not in the model (e.g. a suffix key): render as-is
                        out_group.0.push(PathSegment {
                            access_strategy: AccessStrategy::Named,
                            selector: PathSelector::Key(key.clone()),
                        });
                        i += 1;
                        continue;
                    }
                };
                out_group.0.push(PathSegment {
                    access_strategy: AccessStrategy::Named,
                    selector: PathSelector::Key(key.clone()),
                });
                if i + 1 < total && matches!(flat[i + 1], PathSelector::Wildcard) {
                    let last_wildcard = i + 2 >= total;
                    let index_it = !last_wildcard || index_last_wildcard;
                    if index_it && cardinality_of(props) == Cardinality::Array {
                        let index = indices.next().copied().unwrap_or(0);
                        out_group.0.push(PathSegment {
                            access_strategy: AccessStrategy::Positional,
                            selector: PathSelector::Index(index as isize),
                        });
                    }
                    // single cardinality (or dropped last wildcard): no segment
                    i += 2;
                } else {
                    i += 1;
                }
                current_group = props;
            }
            PathSelector::Wildcard => {
                // stray wildcard not owned by a model field: index it
                let last_wildcard = i + 1 >= total;
                if !last_wildcard || index_last_wildcard {
                    let index = indices.next().copied().unwrap_or(0);
                    out_group.0.push(PathSegment {
                        access_strategy: AccessStrategy::Positional,
                        selector: PathSelector::Index(index as isize),
                    });
                }
                i += 1;
            }
            other => {
                out_group.0.push(PathSegment {
                    access_strategy: other_strategy(other),
                    selector: other.clone(),
                });
                i += 1;
            }
        }
    }

    let out = RecursiveDescentSegments(vec![out_group]);
    Ok(out.to_string())
}

/// Data path with wildcards KEPT as `[*]` (no index substitution): strips
/// the structural `group:fields[*]` pairs like [`data_path`] but leaves
/// every remaining wildcard in place. Used by the filter subdomain to
/// iterate all values of a field (go's JsonPathToValue with
/// `replaceArrayPathPlaceholderWithActualIndexes=false`).
pub fn data_path_keep_wildcards(template: &str) -> Result<String, MetadatamodelError> {
    let segments = parse_template(template)?;

    let mut out_groups: Vec<RecursiveDescentSegment> = Vec::new();
    for group in &segments.0 {
        let mut new_group = RecursiveDescentSegment(Vec::new());
        let mut skip_next_wildcard = false;
        for segment in &group.0 {
            if skip_next_wildcard {
                // the [*] belonging to a group:fields key: drop it too
                skip_next_wildcard = false;
                if matches!(segment.selector, PathSelector::Wildcard) {
                    continue;
                }
            }
            match &segment.selector {
                PathSelector::Key(key) if key == FIELDS_KEY => {
                    skip_next_wildcard = true;
                }
                other => {
                    new_group.0.push(PathSegment {
                        access_strategy: other_strategy(other),
                        selector: other.clone(),
                    });
                }
            }
        }
        out_groups.push(new_group);
    }

    out_groups.retain(|g| !g.0.is_empty());
    if out_groups.is_empty() {
        return Ok("$".to_string());
    }
    Ok(RecursiveDescentSegments(out_groups).to_string())
}

fn other_strategy(selector: &PathSelector) -> AccessStrategy {
    match selector {
        PathSelector::Key(_) => AccessStrategy::Named,
        PathSelector::Index(_) | PathSelector::Slice(_) => AccessStrategy::Positional,
        _ => AccessStrategy::Mixed,
    }
}
