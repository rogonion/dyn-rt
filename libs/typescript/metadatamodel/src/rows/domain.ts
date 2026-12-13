// `rows` subdomain domain: the row-map table — a 2D table whose rows are
// maps keyed by column key (in the flattened view, the `address::RowKey`
// string like `'2.Lat'='1.Geo'@0`), with the column read order held
// separately in `RowTable.columns` so ordering never touches the store.
// (Port of libs/rust/metadatamodel/src/rows/domain.rs.)
//
// TS adaptation: Rust's `HashMap<String, Box<dyn Reflect>>` becomes
// `Record<string, unknown>` — cells are plain values (the reflect layer
// clones them structurally via `reflectClone`).

import { reflectClone } from "@dyn-rt/reflect";

/**
 * One row: column key → cell. Every cell is a value of any type — not just
 * JSON-shaped ones; an absent key is a missing value (the empty-sequence
 * placeholder when rendered positionally, see `to2d`).
 */
export type Row = Record<string, unknown>;

/**
 * One row of the positional 2D form (go's `FlattenedRow`): cells in column
 * order. A missing value is the empty-sequence placeholder.
 */
export type FlattenedRow = unknown[];

/**
 * The positional 2D form (go's `FlattenedTable`, CSV-like
 * `Vec<Vec<cell>>`) — what `from2d` / `to2d` convert to/from the row-map
 * `RowTable`.
 */
export type FlattenedTable = FlattenedRow[];

/**
 * A 2D table as ordered rows of key→cell maps. Acts as the sink for the
 * flattener and the staging ground for the unflattener — and as a generic
 * bridge for row streams (e.g. postgres rows → CSV).
 */
export class RowTable {
  /** The column read order (RowKey strings in the flattened view). This is
   * the ONLY ordering — `rows` are unordered maps. */
  columns: string[];
  /** The rows. */
  rows: Row[];

  constructor(columns: string[]) {
    this.columns = columns;
    this.rows = [];
  }

  static new(columns: string[]): RowTable {
    return new RowTable(columns);
  }

  /** The position of `key` in the column read order. */
  columnIndex(key: string): number | undefined {
    const index = this.columns.indexOf(key);
    return index >= 0 ? index : undefined;
  }

  /**
   * Appends a row at the end (queue push / stack push). Cells keyed
   * outside `columns` are kept in the row (the store is not limited to
   * the read order).
   */
  pushRow(row: Row): void {
    this.rows.push(row);
  }

  /** Prepends a row at the front (stack push from the top). */
  pushRowFront(row: Row): void {
    this.rows.unshift(row);
  }

  /** Inserts a row at `index` (clamped to the end when past it). */
  insertRowAt(index: number, row: Row): void {
    this.rows.splice(Math.min(index, this.rows.length), 0, row);
  }

  /** Removes and returns the last row (queue pop / stack pop). */
  popRow(): Row | undefined {
    return this.rows.pop();
  }

  /** Removes and returns the first row. */
  popRowFront(): Row | undefined {
    return this.rows.length === 0 ? undefined : this.rows.shift();
  }

  /** Removes and returns the row at `index`. */
  removeRowAt(index: number): Row | undefined {
    if (index >= this.rows.length) return undefined;
    return this.rows.splice(index, 1)[0];
  }

  /**
   * Drains all rows (flush), leaving the table empty; the column read
   * order is kept.
   */
  flushRows(): Row[] {
    const out = this.rows;
    this.rows = [];
    return out;
  }

  /** Reads one cell by column key. */
  getCell(rowIndex: number, column: string): unknown {
    const row = this.rows[rowIndex];
    if (row === undefined || !Object.prototype.hasOwnProperty.call(row, column)) return undefined;
    return row[column];
  }

  len(): number {
    return this.rows.length;
  }

  isEmpty(): boolean {
    return this.rows.length === 0;
  }

  /** Iterates the rows in order. */
  iter(): Row[] {
    return this.rows;
  }

  /** Structural clone (cells are cloned via `reflectClone`). */
  clone(): RowTable {
    const out = new RowTable([...this.columns]);
    out.rows = this.rows.map(cloneRow);
    return out;
  }
}

/** Structural clone of a row (each cell cloned via `reflectClone`). */
export function cloneRow(row: Row): Row {
  const out: Row = {};
  for (const key of Object.keys(row)) {
    out[key] = reflectClone(row[key]);
  }
  return out;
}
