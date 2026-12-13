// Core domain: the metadata model as an entity-map structure and its
// vocabulary (port of libs/rust/metadatamodel/src/core/domain.rs).
//
// The metadata model is NOT a concrete struct: it is an EntityMap tree
// (entity maps / sequences / scalars / any value), so it is extensible
// (unknown properties are carried along untouched) and its props can hold
// ANY value — not just JSON — e.g. a hook source reference carrying a real
// in-program function. A *group* is an entity map; its fields live under the
// structural key FIELDS_KEY, which is ALWAYS an array whose first element
// is the map mapping field-name → field/group. Field props are likewise
// always an array (one props map), so a field's `group:path_key` template
// carries `[*]` all the way to the end, e.g. `$['group:fields'][*]['Bio'][*]`.
// The same template fetches the field/group props (schema path, with
// indices substituted) and is post-processed into the actual path to data
// (see application.ts). Name segments use the bracket form —
// `$['group:fields'][*]['Bio'][*]` — so keys of any shape work; alphanumeric
// keys are RECOMMENDED (not mandatory) since they also map to native struct
// fields.

/** A plain object is the TS EntityMap (the reflect "Map" kind). */
export type EntityMap = Record<string, unknown>;

/**
 * The metadata model document: an EntityMap tree (maps, sequences of
 * entities, scalars, and any other prop values — e.g. hook references with
 * real functions). Not a concrete struct — see the module docs.
 */
export type MetadataModel = EntityMap;

/**
 * Structural key holding a group's fields (always an array in the model).
 * Namespaced like the other keys, so templates use the bracket form:
 * `$['group:fields'][*]['Bio'][*]`.
 */
export const FIELDS_KEY = "group:fields";

/**
 * Property keys, namespaced `<section>:<key>` (refinement of go's flat
 * `FieldGroup*`/`Field*`/`Group*`/`Database*` names). Unknown sections are
 * simply carried along — the model is extensible by construction.
 * (Rust's `pub mod props` becomes a const object: `props.GROUP_PATH_KEY`.)
 */
export const props = {
  // group section
  GROUP_PATH_KEY: "group:path_key",
  /** Mandatory record of the node's depth in the metadata model tree: the
   * root group is `0`, its direct fields/groups `1`, and so on. Recorded
   * automatically by `assignDepths`; read strictly with `depthOf` (a missing
   * value is an error). Distinct from `db:join_depth`, which selects
   * database table collections. */
  GROUP_DEPTH: "group:depth",
  GROUP_NAME: "group:name",
  GROUP_DESCRIPTION: "group:description",
  GROUP_MAX_ENTRIES: "group:max_entries",
  GROUP_IS_PRIMARY_KEY: "group:is_primary_key",
  GROUP_READ_ORDER_OF_FIELDS: "group:read_order_of_fields",
  GROUP_TYPE_ANY: "group:type_any",
  GROUP_CARDINALITY: "group:cardinality",

  // field section
  FIELD_DATA_TYPE: "field:data_type",
  FIELD_UI: "field:ui",
  FIELD_CARDINALITY: "field:cardinality",
  FIELD_PLACEHOLDER: "field:placeholder",
  FIELD_DEFAULT_VALUE: "field:default_value",
  FIELD_DATETIME_FORMAT: "field:datetime_format",
  FIELD_SELECT_OPTIONS: "field:select_options",
  FIELD_CHECKBOX_VALUE_IF_TRUE: "field:checkbox_value_if_true",
  FIELD_CHECKBOX_VALUE_IF_FALSE: "field:checkbox_value_if_false",
  FIELD_CHECKBOX_VALUES_USE_IN_VIEW: "field:checkbox_values_use_in_view",
  FIELD_CHECKBOX_VALUES_USE_IN_STORAGE: "field:checkbox_values_use_in_storage",

  // view section
  VIEW_TABLE_LOCK_COLUMN: "view:table_lock_column",
  VIEW_VALUES_IN_SEPARATE_COLUMNS: "view:values_in_separate_columns",
  VIEW_MAX_VALUES_IN_SEPARATE_COLUMNS: "view:max_values_in_separate_columns",
  VIEW_SEPARATE_COLUMNS_HEADER_FORMAT: "view:separate_columns_header_format",
  VIEW_SEPARATE_COLUMNS_HEADER_INDEX: "view:separate_columns_header_index",
  VIEW_MULTIPLE_VALUES_JOIN_SYMBOL: "view:multiple_values_join_symbol",
  VIEW_DISABLE: "view:disable",
  VIEW_TABLE_IN_2D: "view:table_in_2d",
  VIEW_COLUMN_POSITION: "view:column_position",
  VIEW_POSITION_BEFORE: "view:position_before",

  // input/edit section
  INPUT_DISABLE: "input:disable",
  INPUT_PLACEHOLDER: "input:placeholder",
  EDIT_DISABLE_PROPERTIES: "edit:disable_properties",

  // query section
  QUERY_DISABLE_CONDITIONS_EDIT: "query:disable_conditions_edit",
  QUERY_ADD_FULL_TEXT_SEARCH_BOX: "query:add_full_text_search_box",

  // extract section
  EXTRACT_AS_SINGLE_FIELD: "extract:as_single_field",

  // database section
  DB_FIELD_ADD_TO_FULL_TEXT_SEARCH_INDEX: "db:field_add_to_full_text_search_index",
  DB_SKIP_DATA_EXTRACTION: "db:skip_data_extraction",
  DB_TABLE_COLLECTION_UID: "db:table_collection_uid",
  DB_TABLE_COLLECTION_NAME: "db:table_collection_name",
  DB_TABLE_NAME: "db:table_name",
  DB_COLUMN_NAME: "db:column_name",
  DB_FIELD_VALUE_TYPE: "db:field_value_type",
  DB_JOIN_DEPTH: "db:join_depth",
  DB_DISTINCT: "db:distinct",
  DB_SORT_BY_ASC: "db:sort_by_asc",
  DB_LIMIT: "db:limit",
  DB_OFFSET: "db:offset",
} as const;

/**
 * Whether a field/group's VALUES are a single value or a list.
 *
 * Default is `Cardinality.Array` (go compatibility). Choosing
 * `Cardinality.Single` is an explicit, committed choice: every value of the
 * field/group must be single — if the actual data contradicts the
 * declaration, that is a `MetadatamodelError` of kind `CardinalityViolation`,
 * never a dynamic exception.
 *
 * (Rust's `enum Cardinality` becomes a const object + string-literal union:
 * the canonical property values "single"/"array" double as the variants.)
 */
export const Cardinality = {
  /** One single value (object/scalar) per field/group entry. */
  Single: "single",
  /** Every value is a list (array). This is the default. */
  Array: "array",
} as const;
export type Cardinality = (typeof Cardinality)[keyof typeof Cardinality];

/**
 * Parses the property value (`"single"`/`"object"` → Single,
 * `"array"`/`"list"` → Array). Port of `Cardinality::parse`.
 */
export function parseCardinality(value: string): Cardinality | undefined {
  switch (value) {
    case "single":
    case "object":
      return Cardinality.Single;
    case "array":
    case "list":
      return Cardinality.Array;
    default:
      return undefined;
  }
}

/** The canonical property value. Port of `Cardinality::as_str`. */
export function cardinalityAsStr(cardinality: Cardinality): string {
  return cardinality;
}
