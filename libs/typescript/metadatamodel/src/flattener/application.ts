// Flattener subdomain application use case (port of
// libs/rust/metadatamodel/src/flattener/application.rs): convert a deeply
// nested mix of collections (e.g. an array of objects) into a 2D table
// (`rows::RowTable`), using the fieldcolumns extraction of the metadata model
// for column order/skip, and optionally write the table to a destination 2D
// collection (`writeToDestination`).
//
// TS ADAPTATION: the Rust flatten is `async` but does NO IO — the TS port is
// fully SYNC (`flatten`/`writeToDestination` return void, not Promise). The
// boxed-future recursion of the Rust original becomes a plain recursive sync
// function.

import type { RecursiveDescentSegments } from "@dyn-rt/jsonpath";
import { DynObject } from "@dyn-rt/manipulation";
import { asMap, asSequence, mapSet, reflectClone, reflectRef, reflectZero, scalarBool, seqPush } from "@dyn-rt/reflect";
import { NodeId, RowKey } from "../address/index.ts";
import type { MetadataModel } from "../core/domain.ts";
import { FIELDS_KEY, props } from "../core/domain.ts";
import { containsNestedGroups, dataPathModelAware, fieldsOf, isGroup, parseTemplate, pathKeyOf, prop, propsOf, readOrderOf } from "../core/application.ts";
import { MetadatamodelError } from "../error.ts";
import type { ColumnFields } from "../fieldcolumns/index.ts";
import { extract, FieldColumnPosition, fieldRowKey, fieldSeparateRowKey, GroupColumnRef, groupLeafRowKey, maxFlatColumns } from "../fieldcolumns/index.ts";
import { RowTable, cloneRows, emptyCell, to2d as rowsTo2d } from "../rows/index.ts";
import type { FlattenedTable, Row } from "../rows/index.ts";
import type { ConversionNode } from "./domain.ts";

// ===========================================================================
// destination-slot helper (shared with the unflattener)
// ===========================================================================

/** Whether `a` and `b` have incompatible reflect shapes for an in-place
 * `set` apply (different kinds, or different scalar concrete types). */
function kindMismatch(a: unknown, b: unknown): boolean {
  const ra = reflectRef(a);
  const rb = reflectRef(b);
  if (ra !== rb) return true;
  if (ra === "Scalar" && typeof a !== typeof b) return true;
  return false;
}

/**
 * Ensures the destination containers along `segments` exist, walking the
 * DynObject's wrapped source in place with the reflect accessors (only valid
 * for a MUTABLE DynObject). Missing map entries are created as `{}` (or `[]`
 * when the next segment is positional); missing sequence slots are grown with
 * `{}`/`[]` likewise, and a TERMINAL index slot is grown/zeroed to
 * `reflectZero(terminalValue)` so the subsequent `set` can apply the value
 * (TS `set` cannot replace a `null`/kind-mismatched slot — schema-free, no
 * type info — so the slot is zeroed to the value's own shape first). A
 * terminal KEY entry is left to `set` (missing map entries are created by
 * `set` itself), except a kind-mismatched existing entry, which is zeroed.
 *
 * TS adaptation: the Rust original relies on the destination's attached
 * schema to create intermediate structures on `set`; the schema-free TS
 * manipulation layer cannot grow a sequence with a non-scalar element, so the
 * containers are created here explicitly.
 */
export function ensureContainers(destination: DynObject, segments: RecursiveDescentSegments, terminalValue: unknown): void {
  const flat = segments.groups.flatMap((group) => group.segments);
  let current: unknown = destination.source;
  for (let i = 0; i < flat.length; i++) {
    const selector = flat[i]!.selector;
    if (selector.kind === "Root") continue;
    const isTerminal = i === flat.length - 1;
    const next = flat[i + 1]?.selector;
    const nextIsPositional = next !== undefined && (next.kind === "Index" || next.kind === "Slice" || next.kind === "Wildcard");
    if (selector.kind === "Key") {
      const map = asMap(current);
      if (map === undefined) return;
      if (isTerminal) {
        if (Object.prototype.hasOwnProperty.call(map, selector.key) && kindMismatch(map[selector.key], terminalValue)) {
          mapSet(map, selector.key, reflectZero(terminalValue));
        }
        return;
      }
      if (!Object.prototype.hasOwnProperty.call(map, selector.key)) {
        mapSet(map, selector.key, nextIsPositional ? [] : {});
      }
      current = map[selector.key];
    } else if (selector.kind === "Index") {
      const seq = asSequence(current);
      if (seq === undefined) return;
      while (seq.length <= selector.index) {
        seqPush(seq, isTerminal ? reflectZero(terminalValue) : nextIsPositional ? [] : {});
      }
      if (isTerminal && kindMismatch(seq[selector.index], terminalValue)) {
        seq[selector.index] = reflectZero(terminalValue);
      }
      current = seq[selector.index];
    } else {
      return; // wildcard/slice/union mid-path: leave to `set`
    }
  }
}

// ===========================================================================
// Flattener (go's Flattener, pivoted onto RowTable)
// ===========================================================================

/**
 * Converts objects into a row-map table (go's `Flattener`, pivoted onto
 * `RowTable`: rows are key→cell maps, the column key is the leaf's
 * `address::RowKey`).
 *
 * TS adaptation: `flatten`/`writeToDestination` are SYNC (the Rust originals
 * are async but perform no IO).
 */
export class Flattener {
  /** The metadata model describing the source data. */
  model: MetadataModel;
  /** Extracted (and repositioned) column fields driving column order/skip. */
  columnFields: ColumnFields;
  tree: ConversionNode;
  private resultValue: RowTable;

  private constructor(model: MetadataModel, columnFields: ColumnFields, tree: ConversionNode, result: RowTable) {
    this.model = model;
    this.columnFields = columnFields;
    this.tree = tree;
    this.resultValue = result;
  }

  /**
   * Creates a flattener, extracting the default column fields from the model
   * (go's `NewFlattener` + default extraction in `Flatten`).
   */
  static new(model: MetadataModel): Flattener {
    const columnFields = extract(model, {});
    return Flattener.withColumnFields(model, columnFields);
  }

  /**
   * Creates a flattener with caller-provided column fields (go's
   * `WithColumnFields`).
   */
  static withColumnFields(model: MetadataModel, columnFields: ColumnFields): Flattener {
    columnFields.reposition();
    const tree = buildConversionTree(model, "$", NodeId.root(), columnFields, true);
    const columns = columnFields.columns().map((position) => position.rowKey);
    return new Flattener(model, columnFields, tree, RowTable.new(columns));
  }

  /**
   * The current flattened table (go's `GetResult`) — a row-map table whose
   * columns are the unskipped leaf RowKeys in read order.
   */
  result(): RowTable {
    return this.resultValue;
  }

  /** The current result in the positional 2D form (following the column
   * read order). */
  to2d(): FlattenedTable {
    return rowsTo2d(this.resultValue);
  }

  /** Clears the current result (go's `Reset`). */
  reset(): void {
    this.resultValue.rows = [];
  }

  /**
   * Flattens `source` and appends the rows to the result. When the source
   * root is a sequence, each element is flattened individually (go's
   * `Flatten`). SYNC in the TS port (Rust is async but does no IO).
   */
  flatten(source: DynObject): void {
    const src: unknown = source.source;
    const sequence = asSequence(src);
    if (sequence !== undefined) {
      for (let index = 0; index < sequence.length; index++) {
        const element = sequence[index];
        if (element === undefined) continue;
        const rows = recursiveConvert(this.tree, this.model, element, [], []);
        this.resultValue.rows.push(...rows);
      }
    } else {
      const rows = recursiveConvert(this.tree, this.model, src, [], []);
      this.resultValue.rows.push(...rows);
    }
  }

  /**
   * Writes the current result to a destination 2D collection at
   * `$[row][col]`, honoring the unskipped current column read order (go's
   * `WriteToDestination`). SYNC in the TS port. Rows are key→cell maps; the
   * destination columns follow the table's column read order (the unskipped
   * leaf RowKeys), so each cell is written straight from its key.
   */
  writeToDestination(destination: DynObject): void {
    const empty = emptyCell();
    for (let rowIndex = 0; rowIndex < this.resultValue.rows.length; rowIndex++) {
      const row = this.resultValue.rows[rowIndex]!;
      for (let destCol = 0; destCol < this.resultValue.columns.length; destCol++) {
        const key = this.resultValue.columns[destCol]!;
        const cell = Object.prototype.hasOwnProperty.call(row, key) ? row[key] : empty;
        const target = parseTemplate(`$[${rowIndex}][${destCol}]`);
        // TS adaptation: schema-free `set` cannot replace a null/kind-mismatched
        // slot, so the terminal slot is zeroed to the cell's shape first (the
        // Rust serde_json destination replaces null with anything)
        ensureContainers(destination, target, cell);
        try {
          destination.set(target, cell);
        } catch (err) {
          throw MetadatamodelError.manipulation(`write failed at row ${rowIndex} col ${destCol} ('${key}'): ${err instanceof Error ? err.message : String(err)}`);
        }
      }
    }
  }
}

// ---------------------------------------------------------------------------
// conversion tree (go's recursiveInitRecursiveIndexTree)
// ---------------------------------------------------------------------------

/**
 * Builds the conversion tree for `group` (root when `isRoot`, at tree
 * position `node`). A group with no usable fields is an error at the root and
 * skipped when nested (go's `ErrNoGroupFields`).
 */
function buildConversionTree(group: MetadataModel, groupPathKey: string, node: NodeId, columnFields: ColumnFields, isRoot: boolean): ConversionNode {
  const nodeOut: ConversionNode = {
    position: new FieldColumnPosition(RowKey.new(node).toString(), node, groupPathKey),
    children: [],
  };

  const order = readOrderOf(group);
  const fields = fieldsOf(group);

  for (const key of order) {
    const entry = fields[key];
    if (entry === undefined) {
      throw MetadatamodelError.invalidModel(`field ${JSON.stringify(key)} not found in ${JSON.stringify(FIELDS_KEY)}[0]`);
    }
    const entryProps = propsOf(entry);
    const pathKey = pathKeyOf(entryProps);
    const childNode = NodeId.new(key, node.depth + 1);

    if (isGroup(entryProps)) {
      const asSingle = scalarBool(prop(entryProps, props.EXTRACT_AS_SINGLE_FIELD)) ?? false;
      const maxColumns = maxFlatColumns(entryProps);
      if (!asSingle && maxColumns > 0 && !containsNestedGroups(entryProps)) {
        // group-as-separate-columns: one leaf per nested field per column
        const nestedOrder = readOrderOf(entryProps);
        const nestedFields = fieldsOf(entryProps);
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
            );
            pushLeaf(nodeOut, position, columnFields);
          }
        }
        continue;
      }

      // nested group: a child node with its own children
      try {
        nodeOut.children.push(buildConversionTree(entryProps, pathKey, childNode, columnFields, false));
      } catch (err) {
        // go's ErrNoGroupFields: skip empty nested groups (never at the root)
        if (isRoot || !(err instanceof Error) || !err.message.includes("no group fields")) {
          throw err;
        }
      }
      continue;
    }

    // plain field
    const maxColumns = maxFlatColumns(entryProps);
    if (maxColumns > 0) {
      for (let columnIndex = 0; columnIndex < maxColumns; columnIndex++) {
        const position = new FieldColumnPosition(fieldSeparateRowKey(childNode, columnIndex), childNode, pathKey, columnIndex);
        pushLeaf(nodeOut, position, columnFields);
      }
    } else {
      const position = new FieldColumnPosition(fieldRowKey(childNode), childNode, pathKey);
      pushLeaf(nodeOut, position, columnFields);
    }
  }

  if (nodeOut.children.length === 0) {
    throw MetadatamodelError.flatten("no group fields to extract found");
  }
  return nodeOut;
}

/** Adds a leaf child when the position maps to an unskipped column. */
function pushLeaf(node: ConversionNode, position: FieldColumnPosition, columnFields: ColumnFields): void {
  const field = columnFields.getByKey(position.columnKey());
  if (field !== undefined && !field.skip) {
    node.children.push({ position, children: [] });
  }
}

// ---------------------------------------------------------------------------
// recursive convert (go's recursiveConvert) — SYNC in the TS port
// ---------------------------------------------------------------------------

/**
 * The data path a leaf reads: `linearIndexes` address the enclosing group
 * arrays; separate-column leaves additionally index the field's own array
 * with their header index; plain leaves read the field's whole value.
 * Cardinality is model-aware: `single` fields/groups drop their `[*]`.
 */
function leafDataPath(position: FieldColumnPosition, model: MetadataModel, linearIndexes: number[]): RecursiveDescentSegments {
  if (position.groupInSeparateColumns()) {
    // parent group array indexed by the header index, then the bare suffix
    const group = position.group as GroupColumnRef;
    const indexes = [...linearIndexes, group.headerIndex];
    const parent = dataPathModelAware(group.pathKey, model, indexes, true);
    return parseTemplate(`${parent}.${group.fieldKeySuffix}`);
  }
  if (position.fieldInSeparateColumns()) {
    // the field's own array indexed by the column header index
    const headerIndex = position.fieldHeaderIndex as number;
    const indexes = [...linearIndexes, headerIndex];
    return parseTemplate(dataPathModelAware(position.pathKey, model, indexes, true));
  }
  // plain leaf: read the whole value (last wildcard dropped)
  return parseTemplate(dataPathModelAware(position.pathKey, model, linearIndexes, false));
}

/**
 * The data path a group node branches on: the whole group value (last
 * wildcard dropped), with enclosing group arrays indexed.
 */
function groupDataPath(groupTemplate: string, model: MetadataModel, linearIndexes: number[]): RecursiveDescentSegments {
  return parseTemplate(dataPathModelAware(groupTemplate, model, linearIndexes, false));
}

/**
 * Converts `source` into rows according to `node`, branching per array
 * element of nested groups (Cartesian product across group arrays).
 */
function recursiveConvert(node: ConversionNode, model: MetadataModel, source: unknown, linearIndexes: number[], incomingRows: Row[]): Row[] {
  let currentRows = incomingRows;
  if (currentRows.length === 0) {
    currentRows.push({});
  }

  for (const child of node.children) {
    // resolve the child's own value at the current position
    const childSegments =
      child.children.length === 0
        ? leafDataPath(child.position, model, linearIndexes)
        : // group node: read the WHOLE group value (trailing [*] trimmed);
          // branching per array element happens below on the actual kind
          groupDataPath(child.position.pathKey, model, linearIndexes);
    let values: unknown[];
    try {
      values = DynObject.readOnly(source).get(childSegments);
    } catch (err) {
      throw MetadatamodelError.manipulation(err instanceof Error ? err.message : String(err));
    }
    const fieldData: unknown = values.length > 0 ? values[0] : undefined;

    if (child.children.length > 0) {
      // nested group: branch per array element
      const sequence = fieldData !== undefined ? asSequence(fieldData) : undefined;
      if (sequence !== undefined) {
        const collected: Row[] = [];
        for (let i = 0; i < sequence.length; i++) {
          const indexes = [...linearIndexes, i];
          const branchRows = recursiveConvert(child, model, source, indexes, copyTable(currentRows));
          collected.push(...branchRows);
        }
        currentRows = collected;
      } else {
        const indexes = [...linearIndexes, 0];
        currentRows = recursiveConvert(child, model, source, indexes, currentRows);
      }
      continue;
    }

    // leaf: set the cell under the leaf's RowKey in every current row
    const cell = cellValue(fieldData);
    for (const row of currentRows) {
      row[child.position.rowKey] = reflectClone(cell);
    }
  }

  return currentRows;
}

/**
 * Normalizes a found value into a cell: the source value is CLONED as-is
 * (`reflectClone` — any value type, not just JSON-shaped ones); a missing
 * value becomes the empty-sequence placeholder (go's
 * `getCellValueFromFieldData` / `DefaultEmptyColumn`).
 */
function cellValue(fieldData: unknown): unknown {
  return fieldData === undefined ? [] : reflectClone(fieldData);
}

/**
 * Rows are cloned when branching (go's copyTable): each branch gets its own
 * copy so setting cells in one branch does not affect the others — a
 * structural `reflectClone` per cell, see `rows.cloneRows`.
 */
export function copyTable(source: Row[]): Row[] {
  return cloneRows(source);
}
