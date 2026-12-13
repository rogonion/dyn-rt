// `rows` subdomain application: converting between the positional 2D form
// (`FlattenedTable`, e.g. CSV-like) and the row-map form (`RowTable`), plus
// the streaming writer/reader so a `RowTable` can sit in the middle of a row
// pipeline (source rows → from2d → RowTable → unflatten → tree → flatten →
// RowTable → to2d → destination rows).
// (Port of libs/rust/metadatamodel/src/rows/application.rs.)

import { MetadatamodelError } from "../error.ts";
import { RowTable, cloneRow } from "./domain.ts";
import type { FlattenedRow, FlattenedTable, Row } from "./domain.ts";

/**
 * The placeholder cell for a missing value: an empty sequence (go's
 * `DefaultEmptyColumn`).
 */
export function emptyCell(): unknown[] {
  return [];
}

/**
 * Converts ONE positional row (`cells`, cell `i` under `columns[i]`) into
 * its map form. Errors when the width differs from `columns.length`.
 */
export function rowFrom2d(columns: string[], cells: unknown[]): Row {
  if (cells.length !== columns.length) {
    throw MetadatamodelError.rows(`row has ${cells.length} cells but ${columns.length} columns were given`);
  }
  const row: Row = {};
  for (let i = 0; i < columns.length; i++) {
    row[columns[i]!] = cells[i];
  }
  return row;
}

/**
 * Converts ONE map row into its positional 2D form, following `columns`
 * order; a missing key becomes the empty-sequence placeholder (`emptyCell`).
 */
export function rowTo2d(columns: string[], row: Row): FlattenedRow {
  return columns.map((key) => (Object.prototype.hasOwnProperty.call(row, key) ? row[key] : emptyCell()));
}

/**
 * Converts a positional 2D table into a row-map table: `columns[i]` names
 * positional cell `i` of every row. Errors when a row's width differs from
 * `columns.length`.
 */
export function from2d(columns: string[], table: FlattenedTable): RowTable {
  const out = RowTable.new([...columns]);
  for (let rowIndex = 0; rowIndex < table.length; rowIndex++) {
    try {
      out.pushRow(rowFrom2d(columns, table[rowIndex]!));
    } catch (err) {
      if (err instanceof MetadatamodelError && err.kind === "Rows") {
        // re-wrap with the row index, keeping the inner message bare
        // (Rust matches on the variant and prefixes only the raw message)
        throw MetadatamodelError.rows(`row ${rowIndex}: ${err.message.replace(/^rows failed: /, "")}`);
      }
      throw err;
    }
  }
  return out;
}

/**
 * Converts a row-map table into the positional 2D form, following
 * `table.columns` order; a missing key becomes the empty-sequence
 * placeholder (`emptyCell`).
 */
export function to2d(table: RowTable): FlattenedTable {
  return table.rows.map((row) => rowTo2d(table.columns, row));
}

// ---------------------------------------------------------------------------
// streaming writer/reader
// ---------------------------------------------------------------------------

/**
 * Incremental row sink: rows are pushed as they arrive (e.g. per database
 * cursor batch) and flushed into a target `RowTable`, or taken as a whole
 * via `intoTable`.
 */
export class RowTableWriter {
  private tableValue: RowTable;

  constructor(columns: string[]) {
    this.tableValue = RowTable.new(columns);
  }

  static new(columns: string[]): RowTableWriter {
    return new RowTableWriter(columns);
  }

  columns(): string[] {
    return this.tableValue.columns;
  }

  /** Appends a whole row map. */
  pushRow(row: Row): void {
    this.tableValue.pushRow(row);
  }

  /**
   * Appends one positional row (cell `i` under `columns[i]`) — the per-cell
   * streaming form for positional sources.
   */
  pushCells(cells: unknown[]): void {
    this.tableValue.pushRow(rowFrom2d(this.tableValue.columns, cells));
  }

  /** Moves the buffered rows into `target` (leaving the writer empty). */
  flushInto(target: RowTable): void {
    target.columns = [...this.tableValue.columns];
    target.rows.push(...this.tableValue.rows);
    this.tableValue.rows = [];
  }

  table(): RowTable {
    return this.tableValue;
  }

  intoTable(): RowTable {
    return this.tableValue;
  }
}

/**
 * Incremental row reader: walks a `RowTable` row by row (cells are read
 * by key from each row map). Iterable: `for (const row of reader)`.
 */
export class RowTableReader {
  private tableValue: RowTable;
  private nextIndex: number;

  constructor(table: RowTable) {
    this.tableValue = table;
    this.nextIndex = 0;
  }

  static new(table: RowTable): RowTableReader {
    return new RowTableReader(table);
  }

  columns(): string[] {
    return this.tableValue.columns;
  }

  columnIndex(key: string): number | undefined {
    return this.tableValue.columnIndex(key);
  }

  remaining(): number {
    return this.tableValue.rows.length - this.nextIndex;
  }

  /** Reads one cell of the current row by column key. */
  cell(column: string): unknown {
    return this.tableValue.getCell(this.nextIndex, column);
  }

  /** Advances to and returns the next row (`undefined` when exhausted). */
  next(): Row | undefined {
    const row = this.tableValue.rows[this.nextIndex];
    if (row === undefined) return undefined;
    this.nextIndex += 1;
    return row;
  }

  [Symbol.iterator](): IterableIterator<Row> {
    const self = this;
    const iterator: IterableIterator<Row> = {
      next(): IteratorResult<Row> {
        const row = self.next();
        return row === undefined ? { value: undefined, done: true } : { value: row, done: false };
      },
      [Symbol.iterator]() {
        return iterator;
      },
    };
    return iterator;
  }
}

/** Clones a slice of rows (branching copies in the flattener). */
export function cloneRows(rows: Row[]): Row[] {
  return rows.map(cloneRow);
}
