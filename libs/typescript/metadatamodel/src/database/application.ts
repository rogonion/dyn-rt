// Database subdomain application use cases (port of
// libs/rust/metadatamodel/src/database/application.rs, itself a port of
// go-metadatamodel/database): extract the columns of one database table
// collection from a metadata model (`getColumnFields`), and get/set/delete
// field values in source data through those columns (`FieldValue`).
//
// The `db:*` properties drive the mapping:
// - `db:table_collection_uid` or (`db:join_depth` + `db:table_collection_name`)
//   select which table collection's fields are collected,
// - `db:column_name` names the column a field maps to,
// - each field's `group:path_key` template is post-processed (core's
//   `dataPath`) into the actual JSONPath to the field's data.
//
// Rust `Result<T, MetadatamodelError>` becomes "return T or throw
// MetadatamodelError"; `Option` becomes `T | undefined`.

import { AccessStrategy, type RecursiveDescentSegments } from "@dyn-rt/jsonpath";
import { DynObject } from "@dyn-rt/manipulation";
import { reflectClone, reflectRef, scalarNumber } from "@dyn-rt/reflect";
import { NodeId, RowKey } from "../address/index.ts";
import { FIELDS_KEY, cardinalityOf, dataPath, fieldsOf, isGroup, parseTemplate, pathKeyOf, prop, propStr, props, propsOf, readOrderOf, validateModel } from "../core/index.ts";
import type { MetadataModel } from "../core/index.ts";
import { MetadatamodelError } from "../error.ts";
import type { PropMatch } from "../fieldcolumns/index.ts";
import { ColumnFields } from "./domain.ts";

// ---------------------------------------------------------------------------
// get_column_fields
// ---------------------------------------------------------------------------

/** Options for `getColumnFields` (go's `GetColumnFields` builder fields). */
export interface GetColumnFieldsOptions {
  /** Select by `db:table_collection_uid`. */
  tableCollectionUid?: string;
  /** Select by `db:join_depth` (requires `tableCollectionName` too). */
  joinDepth?: number;
  /** Select by `db:table_collection_name` (requires `joinDepth` too). */
  tableCollectionName?: string;
  /** Skip a field/group whose props match one of the entries (collection
   * only — descent into the group's fields still happens). */
  skip?: PropMatch;
  /** Collect only field/groups whose props match one of the entries. */
  add?: PropMatch;
}

/**
 * Extracts the database columns of one table collection from the metadata
 * model (go's `GetColumnFields.Get`). Requires `tableCollectionUid` OR
 * both `joinDepth` and `tableCollectionName`.
 */
export function getColumnFields(model: MetadataModel, options: GetColumnFieldsOptions): ColumnFields {
  validateModel(model);
  if (options.tableCollectionUid === undefined && (options.joinDepth === undefined || options.tableCollectionName === undefined)) {
    throw MetadatamodelError.getColumnFields("db:table_collection_uid or db:join_depth and db:table_collection_name is required");
  }

  const out = ColumnFields.new();
  walkFields(model, NodeId.root(), options, out);
  return out;
}

/**
 * Recursive walk over every field/group of `model` (at tree position `node`)
 * in read order (go's `iter.ForEach` as used by `GetColumnFields.Get`).
 */
function walkFields(model: MetadataModel, node: NodeId, options: GetColumnFieldsOptions, out: ColumnFields): void {
  const fields = fieldsOf(model);
  const order = readOrderOf(model);

  for (const key of order) {
    const entry = fields[key];
    if (entry === undefined) {
      throw MetadatamodelError.invalidModel(`field ${JSON.stringify(key)} not found in ${FIELDS_KEY}[0]`);
    }
    const fieldProps = propsOf(entry);
    const childNode = NodeId.new(key, node.depth + 1);

    // skip / add affect collection only — descent into groups continues
    const skipped = options.skip !== undefined && options.skip.isValid() && options.skip.firstMatch(fieldProps);
    const notAdded = options.add !== undefined && options.add.isValid() && !options.add.firstMatch(fieldProps);
    if (skipped || notAdded) {
      if (isGroup(fieldProps)) {
        walkFields(fieldProps, childNode, options, out);
      }
      continue;
    }

    // the table collection criterion
    let matches: boolean;
    if (options.tableCollectionUid !== undefined) {
      matches = propStr(fieldProps, props.DB_TABLE_COLLECTION_UID) === options.tableCollectionUid;
    } else {
      const depthValue = scalarNumber(prop(fieldProps, props.DB_JOIN_DEPTH));
      // Rust: `depth as i64 == options.join_depth.unwrap_or(i64::MIN)`
      const depthMatches = depthValue !== undefined && Math.trunc(depthValue) === (options.joinDepth ?? -(2 ** 63));
      const nameMatches = propStr(fieldProps, props.DB_TABLE_COLLECTION_NAME) === options.tableCollectionName;
      matches = depthMatches && nameMatches;
    }
    if (!matches) {
      // non-matching subtree: do not descend into it
      continue;
    }

    if (isGroup(fieldProps)) {
      walkFields(fieldProps, childNode, options, out);
      continue;
    }

    // the SQL column name must be present and unique (duplicate detection
    // stays on db:column_name); the column KEY is the field's RowKey
    const columnName = propStr(fieldProps, props.DB_COLUMN_NAME) ?? "";
    if (columnName === "") {
      throw MetadatamodelError.getColumnFields(`db:column_name not found in field/group property ${JSON.stringify(key)}`);
    }
    if (out.fields.some(([, p]) => propStr(p, props.DB_COLUMN_NAME) === columnName)) {
      throw MetadatamodelError.getColumnFields(`duplicate db:column_name '${columnName}' found`);
    }
    const rowKey = RowKey.new(childNode).toString();
    out.readOrder.push(rowKey);
    out.fields.push([rowKey, reflectClone(fieldProps)]);
  }
}

// ---------------------------------------------------------------------------
// field value (get / set / delete in source data through the columns)
// ---------------------------------------------------------------------------

/**
 * Builds the JSONPath to a column's data in the source: the field's
 * `group:path_key` template post-processed by core's `dataPath`, with
 * `suffixPath` appended (go's `FieldValue.getJsonPathToValue`).
 *
 * When `sourceIsArray` is true the source root is itself a sequence, so
 * the first index addresses the root entry and the remaining indices the
 * template's wildcards.
 */
export function fieldValuePath(columnFields: ColumnFields, rowKey: string, suffixPath: string, indices: number[], sourceIsArray: boolean): RecursiveDescentSegments {
  if (rowKey === "") {
    throw MetadatamodelError.fieldValue("column row key is empty");
  }
  const props = columnFields.get(rowKey);
  if (props === undefined) {
    throw MetadatamodelError.fieldValue(`column with row key '${rowKey}' not found`);
  }
  const template = pathKeyOf(props);
  const cardinality = cardinalityOf(props);

  let rootIndex: number | undefined;
  let wildcardIndices: number[];
  if (sourceIsArray) {
    rootIndex = indices[0] ?? 0;
    wildcardIndices = indices.slice(1);
  } else {
    wildcardIndices = indices;
  }

  let path = dataPath(template, wildcardIndices, cardinality);
  if (suffixPath !== "") {
    path = `${path}.${suffixPath}`;
  }
  const segments = parseTemplate(path);

  if (rootIndex !== undefined) {
    // source root is a sequence: address the root entry right after `$`
    const firstGroup = segments.groups[0];
    if (firstGroup !== undefined) {
      firstGroup.segments.splice(1, 0, { accessStrategy: AccessStrategy.Positional, selector: { kind: "Index", index: rootIndex } });
    }
  }
  return segments;
}

/**
 * Get/set/delete field values in `source` using the extracted columns (go's
 * `FieldValue`). `sourceIsArray` should be true when the source root is a
 * sequence — `FieldValue.new` detects it automatically.
 */
export class FieldValue {
  /** The source data to manipulate, wrapped in the DynObject entrypoint. */
  obj: DynObject;
  /** The extracted database columns (from `getColumnFields`). */
  columnFields: ColumnFields;
  /** Whether the source root is a sequence (auto-detected in the
   * constructor, like go's `SetSourceData`). */
  sourceIsArray: boolean;

  constructor(source: DynObject, columnFields: ColumnFields) {
    this.obj = source;
    this.columnFields = columnFields;
    this.sourceIsArray = reflectRef(source.source) === "Sequence";
  }

  static new(source: DynObject, columnFields: ColumnFields): FieldValue {
    return new FieldValue(source, columnFields);
  }

  private pathSegments(rowKey: string, suffixPath: string, indices: number[]): RecursiveDescentSegments {
    return fieldValuePath(this.columnFields, rowKey, suffixPath, indices, this.sourceIsArray);
  }

  private static manipulationMessage(err: unknown): string {
    return err instanceof Error ? err.message : String(err);
  }

  /**
   * Gets the value(s) of the column with this RowKey (go's `FieldValue.Get`).
   * Returns one entry per path match.
   */
  get(rowKey: string, suffixPath: string, indices: number[]): unknown[] {
    const segments = this.pathSegments(rowKey, suffixPath, indices);
    try {
      return this.obj.get(segments);
    } catch (err) {
      throw MetadatamodelError.manipulation(FieldValue.manipulationMessage(err));
    }
  }

  /**
   * Sets `value` at the column with this RowKey (go's `FieldValue.Set`),
   * applied as-is (no conversion — conversion/validation of data lives in
   * the runtime kernel stack, not in this shape module).
   * Returns how many values were set.
   */
  set(rowKey: string, value: unknown, suffixPath: string, indices: number[]): number {
    const segments = this.pathSegments(rowKey, suffixPath, indices);
    try {
      return this.obj.set(segments, value);
    } catch (err) {
      throw MetadatamodelError.manipulation(FieldValue.manipulationMessage(err));
    }
  }

  /**
   * Deletes the value(s) of the column with this RowKey (go's `FieldValue.Delete`).
   * Returns how many values were deleted.
   */
  delete(rowKey: string, suffixPath: string, indices: number[]): number {
    const segments = this.pathSegments(rowKey, suffixPath, indices);
    try {
      return this.obj.delete(segments);
    } catch (err) {
      throw MetadatamodelError.manipulation(FieldValue.manipulationMessage(err));
    }
  }
}
