// Data-driven suites for the metadatamodel `unflattener` subdomain
// (ADR 0004/0009): src/unflattener/{domain,application}.ts — converting a 2D
// table back into a nested collection (port of
// libs/rust/metadatamodel/tests/unflattener/main.rs, itself a port of
// go-metadatamodel/unflattener's unflatten_test.go), incl. cardinality-aware
// writes (single-cardinality unwrap, multi-value error / take-first) and a
// flatten→unflatten round-trip. The case tables mirror the Rust ones, adapted
// to plain-object TS values (the Rust ReflectStruct destinations become plain
// objects/arrays compared with reflect `areEqual`).
//
// TS adaptation: the Rust unflatten is async (boxed future, no IO) — the TS
// port is sync, so the tests call `unflattener.unflatten(...)` directly.

import { test } from "vitest";
import { TestReport, newTestTitle } from "@dyn-rt/test-support";
import { DynObject } from "@dyn-rt/manipulation";
import { areEqual } from "@dyn-rt/reflect";
import { assignDepths, FIELDS_KEY, props } from "../src/core/index.ts";
import type { MetadataModel } from "../src/core/index.ts";
import { Flattener } from "../src/flattener/index.ts";
import type { FlattenedTable } from "../src/flattener/index.ts";
import { extract } from "../src/fieldcolumns/index.ts";
import { from2d } from "../src/rows/index.ts";
import type { RowTable } from "../src/rows/index.ts";
import { SingleCellMode, Unflattener } from "../src/unflattener/index.ts";

/** Stamps the mandatory `group:depth` record (enforced at subdomain entry points). */
function stamped(model: MetadataModel): MetadataModel {
  assignDepths(model);
  return model;
}

/**
 * Converts a positional case table into a row-map table, keyed by the model's
 * extracted column RowKeys in (repositioned) read order.
 */
function asRowTable(model: MetadataModel, table: FlattenedTable): RowTable {
  const columnFields = extract(model, {});
  columnFields.reposition();
  const columns = columnFields.columns().map((position) => position.rowKey);
  return from2d(columns, table);
}

// ---------------------------------------------------------------------------
// sample models (same shapes as the flattener suite)
// ---------------------------------------------------------------------------

function fld(pathKey: string, name: string, dataType: string): unknown[] {
  return [
    {
      [props.GROUP_PATH_KEY]: pathKey,
      [props.GROUP_NAME]: name,
      [props.FIELD_DATA_TYPE]: dataType,
    },
  ];
}

function fldPrimary(pathKey: string, name: string, dataType: string): unknown[] {
  return [
    {
      [props.GROUP_PATH_KEY]: pathKey,
      [props.GROUP_NAME]: name,
      [props.FIELD_DATA_TYPE]: dataType,
      [props.GROUP_IS_PRIMARY_KEY]: true,
    },
  ];
}

function fldSingle(pathKey: string, name: string, dataType: string): unknown[] {
  return [
    {
      [props.GROUP_PATH_KEY]: pathKey,
      [props.GROUP_NAME]: name,
      [props.FIELD_DATA_TYPE]: dataType,
      [props.FIELD_CARDINALITY]: "single",
    },
  ];
}

function fieldsMap(fields: Array<[string, unknown[]]>): Record<string, unknown> {
  const map: Record<string, unknown> = {};
  for (const [key, entry] of fields) {
    map[key] = entry;
  }
  return map;
}

function grp(pathKey: string, name: string, fields: Array<[string, unknown[]]>): unknown[] {
  return [
    {
      [props.GROUP_PATH_KEY]: pathKey,
      [props.GROUP_NAME]: name,
      [FIELDS_KEY]: [fieldsMap(fields)],
    },
  ];
}

function userModel(): MetadataModel {
  return {
    [props.GROUP_PATH_KEY]: "$",
    [props.GROUP_NAME]: "User",
    [FIELDS_KEY]: [
      fieldsMap([
        ["ID", fldPrimary("$['group:fields'][*]['ID'][*]", "ID", "Number")],
        ["Name", fld("$['group:fields'][*]['Name'][*]", "Name", "Text")],
        ["Email", fld("$['group:fields'][*]['Email'][*]", "Email", "Text")],
      ]),
    ],
  };
}

function employeeModel(): MetadataModel {
  return {
    [props.GROUP_PATH_KEY]: "$",
    [props.GROUP_NAME]: "Employee",
    [FIELDS_KEY]: [
      fieldsMap([
        ["ID", fldPrimary("$['group:fields'][*]['ID'][*]", "ID", "Number")],
        [
          "Profile",
          grp("$['group:fields'][*]['Profile'][*]", "Profile", [
            ["Name", fld("$['group:fields'][*]['Profile'][*]['group:fields'][*]['Name'][*]", "Name", "Text")],
            ["Age", fld("$['group:fields'][*]['Profile'][*]['group:fields'][*]['Age'][*]", "Age", "Number")],
            [
              "Address",
              grp("$['group:fields'][*]['Profile'][*]['group:fields'][*]['Address'][*]", "Address", [
                ["Street", fld("$['group:fields'][*]['Profile'][*]['group:fields'][*]['Address'][*]['group:fields'][*]['Street'][*]", "Street", "Text")],
                ["City", fld("$['group:fields'][*]['Profile'][*]['group:fields'][*]['Address'][*]['group:fields'][*]['City'][*]", "City", "Text")],
                ["ZipCode", fld("$['group:fields'][*]['Profile'][*]['group:fields'][*]['Address'][*]['group:fields'][*]['ZipCode'][*]", "ZipCode", "Text")],
              ]),
            ],
          ]),
        ],
        ["Skills", fld("$['group:fields'][*]['Skills'][*]", "Skills", "Text")],
      ]),
    ],
  };
}

function userBioModel(): MetadataModel {
  return {
    [props.GROUP_PATH_KEY]: "$",
    [props.GROUP_NAME]: "User",
    [FIELDS_KEY]: [
      fieldsMap([
        ["ID", fldPrimary("$['group:fields'][*]['ID'][*]", "ID", "Number")],
        ["Bio", fldSingle("$['group:fields'][*]['Bio'][*]", "Bio", "Boolean")],
      ]),
    ],
  };
}

// ---------------------------------------------------------------------------
// table helpers (cells are plain values)
// ---------------------------------------------------------------------------

/** A number field's whole value (array of numbers) as a cell. */
function cellsI(values: number[]): unknown {
  return values;
}

/** A string field's whole value (array of strings) as a cell. */
function cellsS(values: string[]): unknown {
  return values;
}

// ---------------------------------------------------------------------------
// cases
// ---------------------------------------------------------------------------

type UnflattenOp =
  | { kind: "Users"; table: FlattenedTable; expected: unknown }
  | { kind: "Employees"; table: FlattenedTable; expected: unknown }
  | {
      kind: "Bio";
      table: FlattenedTable;
      expected: unknown | undefined;
      expectError: string | undefined;
      mode: SingleCellMode;
    };

interface UnflattenCase {
  testTitle?: string;
  model: () => MetadataModel;
  op: UnflattenOp;
}

const unflattenCases: UnflattenCase[] = [
  // go case 1: simple user
  {
    testTitle: "simple user table unflattens to a one-element collection (go case 1)",
    model: userModel,
    op: {
      kind: "Users",
      table: [[cellsI([101]), cellsS(["Alice"]), cellsS(["alice@example.com"])]],
      expected: [{ ID: [101], Name: ["Alice"], Email: ["alice@example.com"] }],
    },
  },
  // go case 2-like: nested employee, one row
  {
    testTitle: "nested employee row unflattens into nested groups (go case 2)",
    model: employeeModel,
    op: {
      kind: "Employees",
      table: [[cellsI([500]), cellsS(["Bob"]), cellsI([30]), cellsS(["123 Tech Ln"]), cellsS(["Silicon Valley"]), cellsS(["94000"]), cellsS(["Go", "Rust"])]],
      expected: [
        {
          ID: [500],
          Skills: ["Go", "Rust"],
          Profile: [
            {
              Name: ["Bob"],
              Age: [30],
              Address: [{ Street: ["123 Tech Ln"], City: ["Silicon Valley"], ZipCode: ["94000"] }],
            },
          ],
        },
      ],
    },
  },
  // cartesian table: rows merge into instances by signature
  {
    testTitle: "cartesian table merges rows into instances by signature (go case 5 inverse)",
    model: employeeModel,
    op: {
      kind: "Employees",
      table: [
        [cellsI([100]), cellsS(["Dev"]), cellsI([30]), cellsS(["Home St"]), cellsS(["Nairobi"]), cellsS(["00100"]), cellsS(["Go"])],
        [cellsI([100]), cellsS(["Dev"]), cellsI([30]), cellsS(["Work Ave"]), cellsS(["Westlands"]), cellsS(["00200"]), cellsS(["Go"])],
        [cellsI([200]), cellsS(["Admin"]), cellsI([40]), cellsS(["Office Rd"]), cellsS(["Mombasa"]), cellsS(["80100"]), cellsS(["Management"])],
        [cellsI([200]), cellsS(["Consultant"]), cellsI([35]), cellsS(["Remote"]), cellsS(["Eldoret"]), cellsS(["30100"]), cellsS(["Management"])],
      ],
      expected: [
        {
          ID: [100],
          Skills: ["Go"],
          Profile: [
            {
              Name: ["Dev"],
              Age: [30],
              Address: [
                { Street: ["Home St"], City: ["Nairobi"], ZipCode: ["00100"] },
                { Street: ["Work Ave"], City: ["Westlands"], ZipCode: ["00200"] },
              ],
            },
          ],
        },
        {
          ID: [200],
          Skills: ["Management"],
          Profile: [
            {
              Name: ["Admin"],
              Age: [40],
              Address: [{ Street: ["Office Rd"], City: ["Mombasa"], ZipCode: ["80100"] }],
            },
            {
              Name: ["Consultant"],
              Age: [35],
              Address: [{ Street: ["Remote"], City: ["Eldoret"], ZipCode: ["30100"] }],
            },
          ],
        },
      ],
    },
  },
  // single-cardinality field: cell sequence unwrapped to the scalar
  {
    testTitle: "single-cardinality field: cell sequence unwrapped to the scalar",
    model: userBioModel,
    op: {
      kind: "Bio",
      table: [[cellsI([7]), [true]]],
      expected: [{ ID: [7], Bio: true }],
      expectError: undefined,
      mode: SingleCellMode.Error,
    },
  },
  // single-cardinality field with >1 values: error in strict mode
  {
    testTitle: "single-cardinality field with 2 values errors in strict mode",
    model: userBioModel,
    op: {
      kind: "Bio",
      table: [[cellsI([7]), [true, false]]],
      expected: undefined,
      expectError: "single-cardinality",
      mode: SingleCellMode.Error,
    },
  },
  // same but TakeFirst
  {
    testTitle: "single-cardinality field with 2 values takes the first in TakeFirst mode",
    model: userBioModel,
    op: {
      kind: "Bio",
      table: [[cellsI([7]), [true, false]]],
      expected: [{ ID: [7], Bio: true }],
      expectError: undefined,
      mode: SingleCellMode.TakeFirst,
    },
  },
];

test("unflatten_cases: 2D table to nested collection (src/unflattener)", () => {
  const report = new TestReport("unflatten_cases", "unflattener: 2D table to nested collection (src/unflattener)");
  for (const testCase of unflattenCases) {
    report.beginCase(newTestTitle(testCase.testTitle));
    try {
      const model = stamped(testCase.model());
      const op = testCase.op;
      const table = asRowTable(model, op.table);
      // TS adaptation: the Rust destinations are typed Vec<Row> structs; here
      // the destination is a plain array of objects grown by the unflattener
      const destination: unknown[] = [];
      const unflattener = Unflattener.new(model, DynObject.new(destination));
      if (op.kind === "Bio") {
        unflattener.singleCellMode = op.mode;
      }
      let error: string | undefined;
      try {
        unflattener.unflatten(table);
      } catch (err) {
        error = String(err);
      }
      if (op.kind === "Bio") {
        if (op.expectError !== undefined) {
          if (error === undefined) {
            report.failCase(`expected error containing ${JSON.stringify(op.expectError)}, got Ok (${JSON.stringify(destination)})`);
          } else if (!error.includes(op.expectError)) {
            report.failCase(`expected error containing ${JSON.stringify(op.expectError)}, got ${error}`);
          }
        } else if (error !== undefined) {
          report.failCase(`unexpected error: ${error}`);
        } else if (!areEqual(destination, op.expected)) {
          report.failCase(`dest: expected ${JSON.stringify(op.expected)}, got ${JSON.stringify(destination)}`);
        }
      } else {
        if (error !== undefined) {
          report.failCase(`unflatten failed: ${error}`);
        } else if (!areEqual(destination, op.expected)) {
          report.failCase(`dest: expected ${JSON.stringify(op.expected)}, got ${JSON.stringify(destination)}`);
        }
      }
    } catch (err) {
      report.failCase(`failed: ${String(err)}`);
    }
  }
  report.finish();
});

// ---------------------------------------------------------------------------
// end-to-end: flatten a collection of employees, then unflatten the table back
// and expect the original collection
// ---------------------------------------------------------------------------

test("flatten_unflatten_roundtrip_case: flatten then unflatten reproduces the source collection (src/flattener + src/unflattener)", () => {
  const report = new TestReport("flatten_unflatten_roundtrip_case", "flatten then unflatten reproduces the source collection (src/flattener + src/unflattener)");
  report.beginCase(newTestTitle("cartesian employees round-trip"));
  try {
    const model = stamped(employeeModel());
    const source = [
      {
        ID: [100],
        Skills: ["Go"],
        Profile: [
          {
            Name: ["Dev"],
            Age: [30],
            Address: [
              { Street: ["Home St"], City: ["Nairobi"], ZipCode: ["00100"] },
              { Street: ["Work Ave"], City: ["Westlands"], ZipCode: ["00200"] },
            ],
          },
        ],
      },
      {
        ID: [200],
        Skills: ["Management"],
        Profile: [
          {
            Name: ["Admin"],
            Age: [40],
            Address: [{ Street: ["Office Rd"], City: ["Mombasa"], ZipCode: ["80100"] }],
          },
        ],
      },
    ];

    const flattener = Flattener.new(model);
    flattener.flatten(DynObject.readOnly(source));

    const destination: unknown[] = [];
    const unflattener = Unflattener.new(model, DynObject.new(destination));
    unflattener.unflatten(flattener.result());
    if (!areEqual(destination, source)) {
      report.failCase(`round-trip: expected ${JSON.stringify(source)}, got ${JSON.stringify(destination)}`);
    }
  } catch (err) {
    report.failCase(`failed: ${String(err)}`);
  }
  report.finish();
});
