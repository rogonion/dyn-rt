// fieldcolumns application: extract the metadata model's fields as flat
// table columns (port of go-metadatamodel/fieldcolumns extraction.go), plus
// the skip operation (column_fields.go) and the group column indexes
// (group_column_indexes.go).
//
// REDONE around `address::NodeId`/`RowKey`: extraction threads the tree id
// from the root (`0.$`), and every column's identity is its RowKey string.
// Walk order is `group:read_order_of_fields` (default: the fields object's
// key order — Rust refinement, go errors when the prop is absent). A group
// is recursed into, unless `extract:as_single_field` is set or it expands
// into separate columns (`view:values_in_separate_columns` with
// `view:max_values_in_separate_columns` > 0 and no nested groups). A field
// with that view prop expands into one column per value index.
//
// Rust `Result<T, MetadatamodelError>` becomes "return T or throw
// MetadatamodelError"; `Option` becomes `T | undefined`.

import { areEqual } from "@dyn-rt/manipulation";
import { asMap, reflectClone, scalarBool, scalarNumber, scalarString } from "@dyn-rt/reflect";
import { NodeId, RowKey } from "../address/index.ts";
import {
  Cardinality,
  FIELDS_KEY,
  cardinalityOf,
  props,
  containsNestedGroups,
  fieldsOf,
  isGroup,
  mergeProps,
  nameOf,
  pathKeyOf,
  prop,
  propsOf,
  readOrderOf,
  setProp,
  validateModel,
} from "../core/index.ts";
import type { EntityMap, MetadataModel } from "../core/index.ts";
import { MetadatamodelError } from "../error.ts";
import { ColumnField, ColumnFields, ColumnMove, FieldColumnPosition, GroupColumnRef } from "./domain.ts";

// ---------------------------------------------------------------------------
// property matching (go's FieldGroupPropertiesMatch, DeepEqual semantics)
// ---------------------------------------------------------------------------

/**
 * A set of property entries that must all be present and deep-equal for a
 * match. `matchingProps` returns the matched subset (merged into nested
 * fields by the extraction).
 *
 * TS adaptation: Rust's `Vec<(String, Box<dyn Reflect>)>` becomes
 * `Array<[string, unknown]>`.
 */
export class PropMatch {
  entries: Array<[string, unknown]>;

  constructor(entries: Array<[string, unknown]> = []) {
    this.entries = entries;
  }

  clone(): PropMatch {
    return new PropMatch(this.entries.map(([key, value]) => [key, reflectClone(value)]));
  }

  isValid(): boolean {
    return this.entries.length > 0;
  }

  /** Whether every entry is present in `props` and deep-equal. */
  firstMatch(props: EntityMap): boolean {
    return this.entries.every(([key, expected]) => {
      const got = prop(props, key);
      return got !== undefined && areEqual(got, expected);
    });
  }

  /** The subset of `entries` present and equal in `props`. */
  matchingProps(props: EntityMap): EntityMap {
    const out: EntityMap = {};
    for (const [key, expected] of this.entries) {
      const got = prop(props, key);
      if (got !== undefined && areEqual(got, expected)) {
        out[key] = reflectClone(expected);
      }
    }
    return out;
  }
}

// ---------------------------------------------------------------------------
// extraction
// ---------------------------------------------------------------------------

/** Options for `extract` (go's extraction options). */
export interface ExtractOptions {
  /** When valid, matching fields/groups get the match merged into their
   * nested fields (go's skip/add propagation). */
  skip?: PropMatch;
  add?: PropMatch;
}

/**
 * Extracts the model's fields as columns, keyed by RowKey. `model` is the
 * root group's props object. `view:column_position` instructions are recorded
 * as pending moves — apply them with `ColumnFields.reposition`.
 */
export function extract(model: MetadataModel, options: ExtractOptions): ColumnFields {
  validateModel(model);
  const out = new ColumnFields();
  const matching: EntityMap = {};
  recursiveExtract(model, NodeId.root(), matching, out, options);
  // recorded view:column_position moves stay pending until `reposition`
  return out;
}

/** Builds the RowKey of a plain field column at `node`. */
export function fieldRowKey(node: NodeId): string {
  return RowKey.new(node).toString();
}

/** Builds the RowKey of a separate-columns field column (header index `i`). */
export function fieldSeparateRowKey(node: NodeId, columnIndex: number): string {
  return RowKey.withFieldIndex(node, columnIndex).toString();
}

/**
 * Builds the RowKey of a group-separate-columns leaf: the sub-field's node
 * with the enclosing group (innermost) as the group chain.
 */
export function groupLeafRowKey(groupNode: NodeId, columnIndex: number, fieldNode: NodeId): string {
  return new RowKey(fieldNode, undefined, [[groupNode, columnIndex]]).toString();
}

function recursiveExtract(group: MetadataModel, node: NodeId, matching: EntityMap, out: ColumnFields, options: ExtractOptions): void {
  const fields = fieldsOf(group);
  const readOrder = readOrderOf(group);

  for (const keySuffix of readOrder) {
    const entry = fields[keySuffix];
    if (entry === undefined) {
      throw MetadatamodelError.invalidModel(`field ${JSON.stringify(keySuffix)} not found in ${FIELDS_KEY}`);
    }
    const fgProps = propsOf(entry);
    const childNode = NodeId.new(keySuffix, node.depth + 1);

    // merge skip/add matches into the inherited matching props
    const fgMatching: EntityMap = reflectClone(matching);
    if (options.skip !== undefined && options.skip.isValid()) {
      mergeProps(fgMatching, options.skip.matchingProps(fgProps));
    }
    if (options.add !== undefined && options.add.isValid()) {
      mergeProps(fgMatching, options.add.matchingProps(fgProps));
    }

    // position override from view:column_position, else inherited
    const positionOverride = extractColumnPosition(fgProps);

    const pathKey = pathKeyOf(fgProps);

    if (isGroup(fgProps)) {
      const asSingle = scalarBool(prop(fgProps, props.EXTRACT_AS_SINGLE_FIELD)) ?? false;
      const maxColumns = maxFlatColumns(fgProps);
      if (!asSingle && maxColumns > 0 && !containsNestedGroups(fgProps)) {
        // group expanded into separate columns: each sub-field
        // becomes a column per value index
        extractGroupAsColumns(fgProps, childNode, pathKey, fgMatching, positionOverride, out, options, maxColumns);
        continue;
      }

      // recurse into the group
      recursiveExtract(fgProps, childNode, fgMatching, out, options);
      continue;
    }

    // plain field (or group as single field)
    const maxColumns = maxFlatColumns(fgProps);
    if (maxColumns > 0) {
      // field expanded into separate columns, one per value index
      for (let columnIndex = 0; columnIndex < maxColumns; columnIndex++) {
        const newField = reflectClone(fgProps) as EntityMap;
        mergeProps(newField, fgMatching);
        addFlatColumnContext(newField, columnIndex);
        const position = new FieldColumnPosition(fieldSeparateRowKey(childNode, columnIndex), childNode, pathKey, columnIndex, undefined, false);
        appendField(newField, position, out);
        if (positionOverride !== undefined) {
          recordMove(out, positionOverride);
        }
      }
      continue;
    }

    // plain field, single column
    const newField = reflectClone(fgProps) as EntityMap;
    mergeProps(newField, fgMatching);
    const position = new FieldColumnPosition(fieldRowKey(childNode), childNode, pathKey, undefined, undefined, false);
    appendField(newField, position, out);
    if (positionOverride !== undefined) {
      recordMove(out, positionOverride);
    }
  }
}

/**
 * Records a reposition instruction: the last appended column moves
 * before/after the `view:column_position` destination (identified by its
 * `group:path_key` template).
 */
function recordMove(out: ColumnFields, overridePos: FieldColumnPosition): void {
  const last = out.order[out.order.length - 1];
  if (last === undefined) {
    return;
  }
  out.pushMove(new ColumnMove(last.rowKey, overridePos.pathKey, overridePos.positionBefore));
}

/**
 * A non-nested group with separate columns: each sub-field becomes one
 * column per value index, keyed by the group-leaf RowKey.
 */
function extractGroupAsColumns(
  fgProps: MetadataModel,
  groupNode: NodeId,
  pathKey: string,
  fgMatching: EntityMap,
  positionOverride: FieldColumnPosition | undefined,
  out: ColumnFields,
  options: ExtractOptions,
  maxColumns: number,
): void {
  const nestedFields = fieldsOf(fgProps);
  const nestedOrder = readOrderOf(fgProps);
  for (let columnIndex = 0; columnIndex < maxColumns; columnIndex++) {
    for (const nestedSuffix of nestedOrder) {
      const nestedEntry = nestedFields[nestedSuffix];
      if (nestedEntry === undefined) {
        throw MetadatamodelError.invalidModel(`nested field ${JSON.stringify(nestedSuffix)} not found`);
      }
      const nestedProps = propsOf(nestedEntry);
      const newField = reflectClone(nestedProps) as EntityMap;
      mergeProps(newField, fgMatching);
      addFlatColumnContext(newField, columnIndex);
      const nestedKey = pathKeyOf(nestedProps);
      const fieldNode = NodeId.new(nestedSuffix, groupNode.depth + 1);
      const position = new FieldColumnPosition(
        groupLeafRowKey(groupNode, columnIndex, fieldNode),
        fieldNode,
        nestedKey,
        undefined,
        new GroupColumnRef(groupNode, pathKey, columnIndex, nestedSuffix),
        false,
      );
      appendField(newField, position, out);
      if (positionOverride !== undefined) {
        recordMove(out, positionOverride);
      }
    }
  }
}

/**
 * Maximum number of separate columns for a field/group: the
 * `view:max_values_in_separate_columns` value when
 * `view:values_in_separate_columns` is true (groups containing nested
 * groups force -1), else -1. A `single` cardinality caps it at 1.
 */
export function maxFlatColumns(fgProps: MetadataModel): number {
  let maxColumns = -1;
  const inSeparate = scalarBool(prop(fgProps, props.VIEW_VALUES_IN_SEPARATE_COLUMNS)) ?? false;
  if (inSeparate) {
    if (isGroup(fgProps) && containsNestedGroups(fgProps)) {
      return -1;
    }
    const value = prop(fgProps, props.VIEW_MAX_VALUES_IN_SEPARATE_COLUMNS);
    if (value !== undefined) {
      const num = scalarNumber(value);
      if (num === undefined) {
        throw MetadatamodelError.invalidModel(`${JSON.stringify(props.VIEW_MAX_VALUES_IN_SEPARATE_COLUMNS)} is not a number`);
      }
      // Rust: `as i64` truncates toward zero
      maxColumns = Math.trunc(num);
    }
    if (cardinalityOf(fgProps) === Cardinality.Single && maxColumns > 1) {
      maxColumns = 1;
    }
  }
  return maxColumns;
}

/**
 * Reads `view:column_position` (`{ group:path_key, view:position_before,
 * view:separate_columns_header_index }`).
 */
function extractColumnPosition(fgProps: MetadataModel): FieldColumnPosition | undefined {
  const value = prop(fgProps, props.VIEW_COLUMN_POSITION);
  if (value === undefined) {
    return undefined;
  }
  const obj = asMap(value);
  if (obj === undefined) {
    return undefined;
  }
  const pathKey = scalarString(obj[props.GROUP_PATH_KEY]);
  if (pathKey === undefined) {
    return undefined;
  }
  return new FieldColumnPosition("", NodeId.root(), pathKey, undefined, undefined, scalarBool(obj[props.VIEW_POSITION_BEFORE]) ?? false);
}

/**
 * Stamps a separate-column field copy with its header index and name (go's
 * addFlatColumnContext): the `[*]` in the header format is replaced by the
 * 1-based column number, else `"<name> <n>"`.
 */
function addFlatColumnContext(field: EntityMap, columnIndex: number): void {
  const headerFormat = scalarString(prop(field, props.VIEW_SEPARATE_COLUMNS_HEADER_FORMAT));
  const baseName = nameOf(field, "");
  setProp(field, props.VIEW_SEPARATE_COLUMNS_HEADER_INDEX, columnIndex);
  const newName = headerFormat !== undefined && headerFormat !== "" ? headerFormat.replace("[*]", String(columnIndex + 1)) : `${baseName} ${columnIndex + 1}`;
  setProp(field, props.GROUP_NAME, newName);
}

function appendField(field: MetadataModel, position: FieldColumnPosition, out: ColumnFields): void {
  // converter/validator references are not resolved here anymore — conversion
  // and validation of data live in the runtime kernel stack (key-router
  // lookups + fn invocations), not in this shape module
  const column = new ColumnField(reflectClone(field), undefined, undefined, false);
  out.fields[position.rowKey] = column;
  out.order.push(position);
}

// ---------------------------------------------------------------------------
// skip (column_fields.go)
// ---------------------------------------------------------------------------

/**
 * Marks columns to skip: a valid skip-match skips the column; a valid
 * add-match keeps it only when it matches. (Rust: `ColumnFields::skip`,
 * defined in application.rs because it needs `PropMatch`.)
 */
export function skip(columnFields: ColumnFields, skipMatch?: PropMatch, addMatch?: PropMatch): void {
  for (const field of Object.values(columnFields.fields)) {
    field.skip = false;
    if (skipMatch !== undefined && skipMatch.isValid() && skipMatch.firstMatch(field.props)) {
      field.skip = true;
    }
    if (addMatch !== undefined && addMatch.isValid() && !addMatch.firstMatch(field.props)) {
      field.skip = true;
    }
  }
}

// ---------------------------------------------------------------------------
// group column indexes (group_column_indexes.go) — used by flattener and
// unflattener to know which columns belong to each group
// ---------------------------------------------------------------------------

/**
 * Fast lookup index identifying which columns to read at a group (go's
 * `GroupColumnIndexes`): indexes into the unskipped read order
 * (`ColumnFields.columns`).
 */
export class GroupColumnIndexes {
  /** Primary key columns. */
  primary: number[];
  /** All columns of the group. */
  all: number[];

  constructor() {
    this.primary = [];
    this.all = [];
  }
}

/**
 * Retrieves the column indexes (primary and all) of `group` within
 * `columnFields` (go's `GroupsColumnsIndexesRetrieval.Get`).
 */
export function groupColumnIndexes(columnFields: ColumnFields, group: MetadataModel): GroupColumnIndexes {
  return groupColumnIndexesAt(columnFields, group, NodeId.root());
}

/**
 * Same as `groupColumnIndexes`, but for the group at tree position `node`
 * (used when recursing into nested groups, where the root id does not apply).
 */
export function groupColumnIndexesAt(columnFields: ColumnFields, group: MetadataModel, node: NodeId): GroupColumnIndexes {
  // no validateModel here: this is also called on NESTED groups internally
  // (their depth is >= 1); the model was validated at `extract`
  const indexes = new GroupColumnIndexes();
  collectGroupColumnIndexes(columnFields, group, node, true, false, indexes);
  return indexes;
}

/**
 * The leaf positions a field (or group-as-separate-columns) contributes:
 * one per separate column when `maxColumns > 0`, else a single one.
 */
function leafPositions(node: NodeId, pathKey: string, maxColumns: number): FieldColumnPosition[] {
  const positions: FieldColumnPosition[] = [];
  if (maxColumns > 0) {
    for (let columnIndex = 0; columnIndex < maxColumns; columnIndex++) {
      positions.push(new FieldColumnPosition(fieldSeparateRowKey(node, columnIndex), node, pathKey, columnIndex, undefined, false));
    }
  } else {
    positions.push(new FieldColumnPosition(fieldRowKey(node), node, pathKey, undefined, undefined, false));
  }
  return positions;
}

function appendColumnIndex(columnFields: ColumnFields, position: FieldColumnPosition, isPrimary: boolean, isAll: boolean, indexes: GroupColumnIndexes): void {
  if (columnFields.getByKey(position.rowKey) === undefined) {
    throw MetadatamodelError.invalidModel(`column '${position.rowKey}' not found in column fields`);
  }
  const unskippedIndex = columnFields.columns().findIndex((p) => p.rowKey === position.rowKey);
  if (unskippedIndex >= 0) {
    if (isAll) {
      indexes.all.push(unskippedIndex);
    }
    if (isPrimary) {
      indexes.primary.push(unskippedIndex);
    }
  }
}

function collectGroupColumnIndexes(columnFields: ColumnFields, group: MetadataModel, node: NodeId, isAll: boolean, forcePrimary: boolean, indexes: GroupColumnIndexes): void {
  const order = readOrderOf(group);
  const fields = fieldsOf(group);

  for (const key of order) {
    const entry = fields[key];
    if (entry === undefined) {
      throw MetadatamodelError.invalidModel(`field ${JSON.stringify(key)} not found in ${FIELDS_KEY}[0]`);
    }
    const fieldProps = propsOf(entry);
    const childNode = NodeId.new(key, node.depth + 1);
    const fieldIsPrimary = forcePrimary || (scalarBool(prop(fieldProps, props.GROUP_IS_PRIMARY_KEY)) ?? false);
    const pathKey = pathKeyOf(fieldProps);

    if (isGroup(fieldProps)) {
      const asSingle = scalarBool(prop(fieldProps, props.EXTRACT_AS_SINGLE_FIELD)) ?? false;
      const maxColumns = maxFlatColumns(fieldProps);
      if (!asSingle && maxColumns > 0 && !containsNestedGroups(fieldProps)) {
        // group-as-separate-columns: leaves per nested field per column
        const nestedOrder = readOrderOf(fieldProps);
        const nestedFields = fieldsOf(fieldProps);
        for (let columnIndex = 0; columnIndex < maxColumns; columnIndex++) {
          for (const nestedSuffix of nestedOrder) {
            const nestedEntry = nestedFields[nestedSuffix];
            if (nestedEntry === undefined) {
              throw MetadatamodelError.invalidModel(`nested field ${JSON.stringify(nestedSuffix)} not found`);
            }
            const nestedKey = pathKeyOf(propsOf(nestedEntry));
            const fieldNode = NodeId.new(nestedSuffix, childNode.depth + 1);
            const position = new FieldColumnPosition(
              groupLeafRowKey(childNode, columnIndex, fieldNode),
              fieldNode,
              nestedKey,
              undefined,
              new GroupColumnRef(childNode, pathKey, columnIndex, nestedSuffix),
              false,
            );
            appendColumnIndex(columnFields, position, fieldIsPrimary, true, indexes);
          }
        }
        continue;
      }
      if (asSingle) {
        // processed as a plain field below
      } else {
        // nested group: contributes no columns itself; its primary
        // keys bubble up when the group is primary
        if (fieldIsPrimary) {
          collectGroupColumnIndexes(columnFields, fieldProps, childNode, false, true, indexes);
        }
        continue;
      }
    }

    // plain field (or group as single field)
    const maxColumns = maxFlatColumns(fieldProps);
    for (const position of leafPositions(childNode, pathKey, maxColumns)) {
      appendColumnIndex(columnFields, position, fieldIsPrimary, isAll, indexes);
    }
  }
}
