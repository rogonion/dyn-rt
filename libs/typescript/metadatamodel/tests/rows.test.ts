// Data-driven suite for the metadatamodel `rows` subdomain (ADR 0004/0009):
// src/rows/{domain,application}.ts — the row-map table (RowTable), 2D
// conversions, and the streaming writer/reader. Mirrors
// libs/rust/metadatamodel/tests/rows/main.rs.

import { test } from "vitest";
import { TestReport, newTestTitle } from "@dyn-rt/test-support";
import { areEqual } from "@dyn-rt/reflect";
import { renderStableString } from "../src/groupindex/index.ts";
import { RowTable, RowTableReader, RowTableWriter, cloneRow, cloneRows, emptyCell, from2d, rowFrom2d, rowTo2d, to2d } from "../src/rows/index.ts";
import type { FlattenedTable, Row } from "../src/rows/index.ts";

function columns(): string[] {
  return ["'1.ID'", "'1.Name'", "'1.Skills'@0", "'1.Skills'@1"];
}

function renderRow(row: Row, table: RowTable): string[] {
  return table.columns.map((key) => {
    const cell = Object.prototype.hasOwnProperty.call(row, key) ? row[key] : undefined;
    return cell === undefined ? "<missing>" : renderStableString(cell);
  });
}

/** One single-row stack/queue operation on a RowTable. */
type RowOp =
  | { kind: "pushBack"; value: number }
  | { kind: "pushFront"; value: number }
  | { kind: "insertAt"; index: number; value: number }
  | { kind: "popBack" }
  | { kind: "popFront" }
  | { kind: "removeAt"; index: number }
  | { kind: "flush" };

type RowsOp =
  | { kind: "from2dRoundtrip"; table: FlattenedTable; expected: string[][] }
  | { kind: "from2dWidthError"; needle: string }
  | { kind: "to2dMissingKey" }
  | { kind: "writerReaderStream"; expected: string[][] }
  | { kind: "cloneRows" }
  | { kind: "rowManagement"; ops: RowOp[]; expected: string[] }
  | { kind: "row2dHelpers"; expected: string[] };

interface RowsCase {
  testTitle?: string;
  op: RowsOp;
}

function idRow(id: number): Row {
  return { "'1.ID'": id };
}

const rowsCases: RowsCase[] = [
  {
    testTitle: "from_2d keys cells by column, to_2d renders them back in column order",
    op: {
      kind: "from2dRoundtrip",
      table: [
        [1, "Ann", "rust", "go"],
        [2, "Bo", "c", emptyCell()],
      ],
      expected: [
        ["1", "Ann", "rust", "go"],
        ["2", "Bo", "c", "[]"],
      ],
    },
  },
  {
    testTitle: "from_2d rejects a row whose width differs from the columns",
    op: { kind: "from2dWidthError", needle: "has 3 cells but 4 columns" },
  },
  {
    testTitle: "to_2d renders a missing key as the empty-sequence placeholder",
    op: { kind: "to2dMissingKey" },
  },
  {
    testTitle: "writer push_cells -> flush_into -> reader iterates rows in order",
    op: {
      kind: "writerReaderStream",
      expected: [
        ["1", "Ann", "rust", "go"],
        ["2", "Bo", "c", "[]"],
      ],
    },
  },
  {
    testTitle: "clone_row/clone_rows produce independent structural copies",
    op: { kind: "cloneRows" },
  },
  {
    testTitle: "push front/back/at index, pop front/back, remove at index",
    op: {
      kind: "rowManagement",
      ops: [
        { kind: "pushBack", value: 1 },
        { kind: "pushBack", value: 2 },
        { kind: "pushFront", value: 0 },
        { kind: "insertAt", index: 2, value: 99 },
        { kind: "popBack" },
        { kind: "popFront" },
        { kind: "pushBack", value: 3 },
        { kind: "removeAt", index: 1 },
      ],
      expected: ["1", "3"],
    },
  },
  {
    testTitle: "flush_rows drains all rows and keeps the columns",
    op: {
      kind: "rowManagement",
      ops: [{ kind: "pushBack", value: 1 }, { kind: "pushBack", value: 2 }, { kind: "flush" }],
      expected: [],
    },
  },
  {
    testTitle: "row_from_2d / row_to_2d convert a single row both ways",
    op: {
      kind: "row2dHelpers",
      expected: ["5", "Eve", "[]", "[]"],
    },
  },
];

test("rows_cases: RowTable 2D conversions, placeholder, streaming writer/reader, row management", () => {
  const report = new TestReport("rows_cases", "rows RowTable: 2D conversions, placeholder, streaming writer/reader (src/rows)");
  for (const testCase of rowsCases) {
    report.beginCase(newTestTitle(testCase.testTitle));
    const op = testCase.op;
    try {
      switch (op.kind) {
        case "from2dRoundtrip": {
          const rowTable = from2d(columns(), op.table);
          const back = to2d(rowTable);
          const got = back.map((row) => row.map((cell) => renderStableString(cell)));
          if (JSON.stringify(got) !== JSON.stringify(op.expected)) {
            report.failCase(`roundtrip: expected ${JSON.stringify(op.expected)}, got ${JSON.stringify(got)}`);
          }
          break;
        }
        case "from2dWidthError": {
          let error: string | undefined;
          try {
            from2d(columns(), [[1, "Ann", "rust"]]);
          } catch (err) {
            error = String(err);
          }
          if (error === undefined || !error.includes(op.needle)) {
            report.failCase(`expected error containing ${JSON.stringify(op.needle)}, got ${error ?? "no error"}`);
          }
          break;
        }
        case "to2dMissingKey": {
          const table = new RowTable(columns());
          table.pushRow({ "'1.ID'": 7 });
          const back = to2d(table);
          const got = back[0]!.map((cell) => renderStableString(cell));
          const expected = ["7", "[]", "[]", "[]"];
          if (JSON.stringify(got) !== JSON.stringify(expected)) {
            report.failCase(`missing keys: expected ${JSON.stringify(expected)}, got ${JSON.stringify(got)}`);
          }
          break;
        }
        case "writerReaderStream": {
          const writer = new RowTableWriter(columns());
          const rowsIn: FlattenedTable = [
            [1, "Ann", "rust", "go"],
            [2, "Bo", "c", emptyCell()],
          ];
          for (const row of rowsIn) {
            writer.pushCells(row);
          }
          const target = new RowTable([]);
          writer.flushInto(target);
          if (!writer.table().isEmpty()) {
            report.failCase("flush_into should drain the writer");
            break;
          }
          if (target.columnIndex("'1.Skills'@1") !== 3) {
            report.failCase(`column_index wrong: ${JSON.stringify(target.columnIndex("'1.Skills'@1"))}`);
            break;
          }
          const reader = new RowTableReader(target);
          if (reader.remaining() !== 2) {
            report.failCase(`remaining: expected 2, got ${reader.remaining()}`);
            break;
          }
          const got = [...reader].map((row) => renderRow(row, target));
          if (JSON.stringify(got) !== JSON.stringify(op.expected)) {
            report.failCase(`stream: expected ${JSON.stringify(op.expected)}, got ${JSON.stringify(got)}`);
          }
          break;
        }
        case "cloneRows": {
          // TS adaptation of the Rust `ptr::eq` box-identity check: scalars
          // clone by value in TS, so structural independence is checked with
          // an object cell (a distinct clone with equal content).
          const rows: Row[] = [{ "'1.ID'": { n: 9 } }];
          const cloned = cloneRows(rows);
          const originalCell = rows[0]!["'1.ID'"];
          const clonedCell = cloned[0]!["'1.ID'"];
          if (!areEqual(originalCell, clonedCell)) {
            report.failCase("cloned cell differs");
            break;
          }
          if (originalCell === clonedCell) {
            report.failCase("clone_rows should deep-clone cells");
            break;
          }
          const single = cloneRow(rows[0]!);
          if (!("'1.ID'" in single)) {
            report.failCase("clone_row lost a key");
          }
          break;
        }
        case "rowManagement": {
          const table = new RowTable(["'1.ID'"]);
          for (const rowOp of op.ops) {
            switch (rowOp.kind) {
              case "pushBack":
                table.pushRow(idRow(rowOp.value));
                break;
              case "pushFront":
                table.pushRowFront(idRow(rowOp.value));
                break;
              case "insertAt":
                table.insertRowAt(rowOp.index, idRow(rowOp.value));
                break;
              case "popBack":
                table.popRow();
                break;
              case "popFront":
                table.popRowFront();
                break;
              case "removeAt":
                table.removeRowAt(rowOp.index);
                break;
              case "flush":
                table.flushRows();
                break;
            }
          }
          const got = table.rows.map((row) => renderStableString(row["'1.ID'"]));
          if (JSON.stringify(got) !== JSON.stringify(op.expected)) {
            report.failCase(`row ops: expected ${JSON.stringify(op.expected)}, got ${JSON.stringify(got)}`);
            break;
          }
          if (JSON.stringify(table.columns) !== JSON.stringify(["'1.ID'"])) {
            report.failCase(`columns must survive row ops: got ${JSON.stringify(table.columns)}`);
          }
          break;
        }
        case "row2dHelpers": {
          const cellsIn: unknown[] = [5, "Eve", emptyCell(), emptyCell()];
          rowFrom2d(columns(), cellsIn); // must not throw
          // drop two keys to show row_to_2d's placeholder on missing keys
          const sparse: Row = { "'1.ID'": 5, "'1.Name'": "Eve" };
          const back = rowTo2d(columns(), sparse);
          const got = back.map((cell) => renderStableString(cell));
          if (JSON.stringify(got) !== JSON.stringify(op.expected)) {
            report.failCase(`row helpers: expected ${JSON.stringify(op.expected)}, got ${JSON.stringify(got)}`);
          }
          break;
        }
      }
    } catch (err) {
      report.failCase(`unexpected error: ${String(err)}`);
    }
  }
  report.finish();
});
