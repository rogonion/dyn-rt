// fieldcolumns domain: the metadata model's fields as columns of a flat
// table (port of libs/rust/metadatamodel/src/fieldcolumns/domain.rs, itself
// a port of go-metadatamodel/fieldcolumns core.go), REDONE around
// `address::RowKey`: a column's identity is its RowKey string
// (`'1.Skills'@0`), and the read order is a plain array of positions — no
// index indirection, no reposition index bookkeeping.
//
// TS adaptation: Rust's `HashMap<String, ColumnField>` becomes
// `Record<string, ColumnField>`; `Vec<T>` becomes `T[]`.

import type { EntityMap } from "../core/domain.ts";
import { NodeId } from "../address/domain.ts";

/**
 * Where a column sits: the field's `address::RowKey` (the column identity)
 * plus the `group:path_key` template and separate-column bookkeeping used
 * for data-path computation.
 */
export class FieldColumnPosition {
  /** The column's RowKey string (e.g. `'1.Skills'@0`, `'4.latitude'='3.Coords'@0`) —
   * the key in `ColumnFields.fields` and the identity in `ColumnFields.order`. */
  rowKey: string;
  /** The field/group's tree id (the RowKey's tree part). */
  node: NodeId;
  /** The field's `group:path_key` template. */
  pathKey: string;
  /** Defined: this column is value index `i` of a field expanded into
   * separate columns (`view:values_in_separate_columns`). */
  fieldHeaderIndex: number | undefined;
  /** Defined: this column is a sub-field of a 1-depth group expanded into
   * separate columns. */
  group: GroupColumnRef | undefined;
  /** `view:position_before`: insert before the destination instead of after
   * (reposition instruction only). */
  positionBefore: boolean;

  constructor(rowKey = "", node = NodeId.root(), pathKey = "", fieldHeaderIndex?: number, group?: GroupColumnRef, positionBefore = false) {
    this.rowKey = rowKey;
    this.node = node;
    this.pathKey = pathKey;
    this.fieldHeaderIndex = fieldHeaderIndex;
    this.group = group;
    this.positionBefore = positionBefore;
  }

  /** The key identifying this column in `ColumnFields.fields`: the RowKey. */
  columnKey(): string {
    return this.rowKey;
  }

  fieldInSeparateColumns(): boolean {
    return this.fieldHeaderIndex !== undefined;
  }

  groupInSeparateColumns(): boolean {
    return this.group !== undefined;
  }
}

/** The enclosing group of a group-separate-columns leaf. */
export class GroupColumnRef {
  /** The group's tree id. */
  node: NodeId;
  /** The group's `group:path_key` template (parent path). */
  pathKey: string;
  /** The group's header index (which value instance this column shows). */
  headerIndex: number;
  /** The sub-field's key within the group. */
  fieldKeySuffix: string;

  constructor(node: NodeId, pathKey: string, headerIndex: number, fieldKeySuffix: string) {
    this.node = node;
    this.pathKey = pathKey;
    this.headerIndex = headerIndex;
    this.fieldKeySuffix = fieldKeySuffix;
  }
}

/**
 * One extracted column: the field's props (deep-copied and merged with any
 * matched parent props) plus bookkeeping.
 */
export class ColumnField {
  /** The field/group props object (owned copy — the model is not mutated). */
  props: EntityMap;
  /** The converter reference matched for the field's data path, when an
   * extraction schema runtime was provided (from its converter registry). */
  converter: EntityMap | undefined;
  /** The validator reference matched for the field's data path, when an
   * extraction schema runtime was provided (from its validator registry). */
  validator: EntityMap | undefined;
  /** Set by the `skip` operation. */
  skip: boolean;

  constructor(props: EntityMap, converter?: EntityMap, validator?: EntityMap, skip = false) {
    this.props = props;
    this.converter = converter;
    this.validator = validator;
    this.skip = skip;
  }
}

/**
 * A reposition instruction (from `view:column_position`): move the column
 * `movedRowKey` before/after the column whose `group:path_key` is
 * `destinationPathKey`.
 */
export class ColumnMove {
  movedRowKey: string;
  destinationPathKey: string;
  before: boolean;

  constructor(movedRowKey: string, destinationPathKey: string, before: boolean) {
    this.movedRowKey = movedRowKey;
    this.destinationPathKey = destinationPathKey;
    this.before = before;
  }
}

/**
 * The extraction result: fields as columns in a flat table. The store
 * (`fields`) is keyed by RowKey; the read order (`order`) is a separate array
 * of positions — ordering never touches the store.
 */
export class ColumnFields {
  /** RowKey → column. */
  fields: Record<string, ColumnField>;
  /** Read order of the columns (positions, incl. separate-column expansion). */
  order: FieldColumnPosition[];
  /** Pending reposition instructions (applied by `reposition`). */
  private pending: ColumnMove[];

  constructor() {
    this.fields = {};
    this.order = [];
    this.pending = [];
  }

  static new(): ColumnFields {
    return new ColumnFields();
  }

  /** Looks a column up by its RowKey. */
  getByKey(rowKey: string): ColumnField | undefined {
    return Object.prototype.hasOwnProperty.call(this.fields, rowKey) ? this.fields[rowKey] : undefined;
  }

  /** The unskipped columns in read order. */
  columns(): FieldColumnPosition[] {
    return this.order.filter((position) => {
      const field = this.getByKey(position.rowKey);
      return field === undefined || !field.skip;
    });
  }

  /** Records a reposition instruction (applied by `reposition`). */
  pushMove(mv: ColumnMove): void {
    this.pending.push(mv);
  }

  /**
   * Applies the recorded reposition instructions to `order`: each move is a
   * plain remove+insert of positions in the array — no index bookkeeping.
   */
  reposition(): void {
    const pending = this.pending;
    this.pending = [];
    for (const mv of pending) {
      const destination = this.order.findIndex((p) => p.pathKey === mv.destinationPathKey);
      if (destination < 0) {
        continue;
      }
      const source = this.order.findIndex((p) => p.rowKey === mv.movedRowKey);
      if (source < 0) {
        continue;
      }
      const dest = mv.before || destination >= this.order.length - 1 ? destination : destination + 1;
      if (dest !== source) {
        const [position] = this.order.splice(source, 1);
        this.order.splice(Math.min(dest, this.order.length), 0, position!);
      }
    }
  }
}
