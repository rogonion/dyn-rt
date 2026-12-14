// Unflattener subdomain application use case (port of
// libs/rust/metadatamodel/src/unflattener/application.rs): convert a 2D table
// back into a deeply nested collection in a destination, grouping rows into
// instances by signature (primary-key columns), and respecting field
// cardinality on write (a `single` field's cell array is unwrapped; more than
// one value errors unless `SingleCellMode.TakeFirst`).
//
// TS ADAPTATION: the Rust unflatten is `async` but does NO IO — the TS port
// is fully SYNC (`unflatten` returns void, not Promise). The boxed-future
// recursion of the Rust original becomes a plain recursive sync function.
//
// The fieldcolumns pieces this subdomain needs (`extract`, `ColumnFields`,
// `groupColumnIndexesAt`, ...) are imported from the sibling `../fieldcolumns`
// submodule; the destination-slot helper `ensureContainers` comes from the
// `flattener` submodule.

import { AccessStrategy } from "@dyn-rt/jsonpath";
import type { RecursiveDescentSegments } from "@dyn-rt/jsonpath";
import { DynObject } from "@dyn-rt/manipulation";
import { asSequence, reflectClone, scalarBool } from "@dyn-rt/reflect";
import { NodeId } from "../address/index.ts";
import type { MetadataModel } from "../core/domain.ts";
import { Cardinality, FIELDS_KEY, props } from "../core/domain.ts";
import { cardinalityOf, containsNestedGroups, dataPathModelAware, fieldsOf, isGroup, parseTemplate, pathKeyOf, prop, propsOf, readOrderOf } from "../core/application.ts";
import { MetadatamodelError } from "../error.ts";
import type { ColumnFields, FieldColumnPosition, GroupColumnRef } from "../fieldcolumns/index.ts";
import { extract, groupColumnIndexesAt, maxFlatColumns } from "../fieldcolumns/index.ts";
import { ensureContainers } from "../flattener/index.ts";
import { GroupCollection, GroupIndexNode, Signature } from "../groupindex/index.ts";
import type { Row, RowTable } from "../rows/index.ts";
import type { GroupIndexTree } from "./domain.ts";
import { defaultSingleCellMode, SingleCellMode } from "./domain.ts";

/**
 * Converts a 2D table into a nested collection written to `destination` (go's
 * `Unflattener`). The destination root is always a collection.
 *
 * TS adaptation: `unflatten` is SYNC (the Rust original is async but performs
 * no IO).
 */
export class Unflattener {
  /** The metadata model describing the destination data. */
  model: MetadataModel;
  /** Extracted (and repositioned) column fields driving column order/skip. */
  columnFields: ColumnFields;
  /**
   * Where the reconstructed collection is written (a DynObject; in the
   * schema-free TS port there is no attached schema to guide set
   * creation/coercion — see `ensureContainers`).
   */
  destination: DynObject;
  /** How to handle a `single`-cardinality field whose cell has >1 values. */
  singleCellMode: SingleCellMode;
  tree: GroupIndexTree;
  index: GroupCollection;

  private constructor(model: MetadataModel, columnFields: ColumnFields, destination: DynObject, singleCellMode: SingleCellMode, tree: GroupIndexTree, index: GroupCollection) {
    this.model = model;
    this.columnFields = columnFields;
    this.destination = destination;
    this.singleCellMode = singleCellMode;
    this.tree = tree;
    this.index = index;
  }

  /**
   * Creates an unflattener, extracting the default column fields from the
   * model (go's `NewUnflattener` + default extraction in `Unflatten`).
   */
  static new(model: MetadataModel, destination: DynObject): Unflattener {
    const columnFields = extract(model, {});
    return Unflattener.withColumnFields(model, columnFields, destination);
  }

  /** Creates an unflattener with caller-provided column fields. */
  static withColumnFields(model: MetadataModel, columnFields: ColumnFields, destination: DynObject): Unflattener {
    columnFields.reposition();
    const tree = buildGroupIndexTree(model, "$", NodeId.root(), columnFields);
    return new Unflattener(model, columnFields, destination, defaultSingleCellMode(), tree, new GroupCollection());
  }

  /**
   * Processes every row of `table` into the destination (go's `Unflatten`).
   * The table is a row-map `RowTable` (e.g. from the flattener, or staged via
   * `rows.from2d`); cells are read by column key (RowKey). SYNC in the TS
   * port (Rust is async but does no IO).
   */
  unflatten(table: RowTable): void {
    for (const row of table.rows) {
      recursiveConvert(this.tree, this.model, this.columnFields, this.destination, this.singleCellMode, this.index, [], row);
    }
  }
}

// ---------------------------------------------------------------------------
// group index tree (go's recursiveInitGroupIndexTree)
// ---------------------------------------------------------------------------

function buildGroupIndexTree(group: MetadataModel, groupPathKey: string, node: NodeId, columnFields: ColumnFields): GroupIndexTree {
  const columnIndexes = groupColumnIndexesAt(columnFields, group, node);
  const tree: GroupIndexTree = {
    pathKey: groupPathKey,
    suffix: "",
    columnIndexes,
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

    if (isGroup(entryProps)) {
      const asSingle = scalarBool(prop(entryProps, props.EXTRACT_AS_SINGLE_FIELD)) ?? false;
      if (asSingle) {
        continue; // processed as a plain field (its columns are already indexed)
      }
      const maxColumns = maxFlatColumns(entryProps);
      if (!containsNestedGroups(entryProps) && maxColumns > 0) {
        continue; // group-as-separate-columns: no child node (go skips it)
      }
      const childNode = NodeId.new(key, node.depth + 1);
      try {
        const child = buildGroupIndexTree(entryProps, pathKey, childNode, columnFields);
        child.suffix = key;
        tree.children.push(child);
      } catch (err) {
        // go's ErrNoGroupFields: skip empty nested groups
        if (!(err instanceof Error) || !err.message.includes("no group fields")) {
          throw err;
        }
      }
    }
  }
  return tree;
}

// ---------------------------------------------------------------------------
// recursive convert (go's recursiveConvert) — SYNC in the TS port
// ---------------------------------------------------------------------------

function recursiveConvert(
  tree: GroupIndexTree,
  model: MetadataModel,
  columnFields: ColumnFields,
  destination: DynObject,
  singleCellMode: SingleCellMode,
  parentCollection: GroupCollection,
  linearIndexes: number[],
  row: Row,
): void {
  // 1. signature from primary key columns (else all columns), read by key
  const columns = columnFields.columns();
  const indexes = tree.columnIndexes.primary.length > 0 ? tree.columnIndexes.primary : tree.columnIndexes.all;
  const signatureKeys: string[] = [];
  for (const colIndex of indexes) {
    const position = columns[colIndex];
    if (position !== undefined) {
      signatureKeys.push(position.rowKey);
    }
  }
  const signature = Signature.default().generateSignature(row, signatureKeys);

  // 2. get/create the instance
  const [instanceIndex, node] = parentCollection.getOrCreateInstance(signature, tree.pathKey);
  const currentPathIndexes = [...linearIndexes, instanceIndex];

  // 3. write this group's field columns (read by RowKey)
  for (const colIndex of tree.columnIndexes.all) {
    const position = columns[colIndex];
    if (position === undefined) continue;
    if (!Object.prototype.hasOwnProperty.call(row, position.rowKey)) continue;
    const cell = row[position.rowKey];
    if (cellIsEmpty(cell)) continue;
    const colField = columnFields.getByKey(position.rowKey);
    if (colField === undefined) continue;

    const target = leafTargetPath(position, model, currentPathIndexes);
    const valueToWrite = valueForCell(cell, colField.props as MetadataModel, singleCellMode);
    // TS adaptation: the schema-free TS `set` cannot grow a sequence with a
    // non-scalar element nor replace a kind-mismatched slot (the Rust original
    // relies on the destination's attached schema for creation), so the
    // containers along the target are ensured (zeroed to the value's shape)
    // before writing
    ensureContainers(destination, target, valueToWrite);
    // `set` applies onto the existing value, which merges into containers; a
    // whole-field (key-terminal) write must replace, so delete the target
    // first (delete on a missing map entry is a no-op; indexed
    // separate-column slots already replace in place and are left alone).
    const lastGroup = target.groups[target.groups.length - 1];
    const lastSegment = lastGroup?.segments[lastGroup.segments.length - 1];
    const keyTerminal = lastSegment !== undefined && lastSegment.selector.kind === "Key";
    if (keyTerminal) {
      try {
        destination.delete(target);
      } catch {
        // Rust: `let _ = destination.delete(...)` — ignored
      }
    }
    try {
      destination.set(target, valueToWrite);
    } catch (err) {
      throw MetadatamodelError.manipulation(`write field failed: ${err instanceof Error ? err.message : String(err)}`);
    }
  }

  // 4. recurse into nested groups
  for (const child of tree.children) {
    const childCollection = node.getOrCreateGroup(child.suffix);
    recursiveConvert(child, model, columnFields, destination, singleCellMode, childCollection, currentPathIndexes, row);
  }
}

/**
 * The target path a cell is written to: the destination root is a
 * collection, so the first path index addresses the root entry; the rest
 * address the nested groups. Separate-column leaves additionally index the
 * field's own array with their header index.
 */
function leafTargetPath(position: FieldColumnPosition, model: MetadataModel, pathIndexes: number[]): RecursiveDescentSegments {
  const rootIndex = pathIndexes[0];
  if (rootIndex === undefined) {
    throw MetadatamodelError.unflatten("no root instance index");
  }

  const indexes = pathIndexes.slice(1);
  let indexLast = false;
  let groupRef: GroupColumnRef | undefined;
  if (position.groupInSeparateColumns()) {
    const group = position.group as GroupColumnRef;
    indexes.push(group.headerIndex);
    indexLast = true;
    groupRef = group;
  } else if (position.fieldInSeparateColumns()) {
    indexes.push(position.fieldHeaderIndex as number);
    indexLast = true;
  }

  const path = groupRef !== undefined ? `${dataPathModelAware(groupRef.pathKey, model, indexes, true)}.${groupRef.fieldKeySuffix}` : dataPathModelAware(position.pathKey, model, indexes, indexLast);
  const segments = parseTemplate(path);
  const firstGroup = segments.groups[0];
  if (firstGroup !== undefined) {
    firstGroup.segments.splice(1, 0, {
      accessStrategy: AccessStrategy.Positional,
      selector: { kind: "Index", index: rootIndex },
    });
  }
  return segments;
}

/**
 * Whether a cell carries no value: the empty-sequence placeholder the
 * flattener emits for a missing value (go's `DefaultEmptyColumn`).
 *
 * TS adaptation: JS has no `Box`/`Option` indirections (`reflectRef` never
 * returns the Rust `Indirection`/`Enum` variants), so the unwrap loop of the
 * Rust original collapses to the plain empty-sequence check.
 */
function cellIsEmpty(cell: unknown): boolean {
  const seq = asSequence(cell);
  return seq !== undefined && seq.length === 0;
}

/**
 * Applies cardinality to a cell before writing: a `single` field's cell
 * sequence is unwrapped (erroring on >1 values unless TakeFirst); an `array`
 * field's cell is written as-is. The TS port is schema-free, so no
 * conversion into an element type happens on write — the value is applied
 * as-is.
 */
function valueForCell(cell: unknown, fieldProps: MetadataModel, singleCellMode: SingleCellMode): unknown {
  const cardinality = cardinalityOf(fieldProps);
  if (cardinality === Cardinality.Single) {
    const seq = asSequence(cell);
    if (seq !== undefined) {
      if (seq.length === 0) return [];
      if (seq.length === 1) return reflectClone(seq[0]);
      if (singleCellMode === SingleCellMode.Error) {
        throw MetadatamodelError.unflatten(`single-cardinality field cell has ${seq.length} values`);
      }
      // SingleCellMode.TakeFirst
      return reflectClone(seq[0]);
    }
    return reflectClone(cell);
  }
  return reflectClone(cell);
}

/** Re-export so callers can name the node type. */
export type Node = GroupIndexNode;
