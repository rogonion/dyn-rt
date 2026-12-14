// Data-driven suites for the metadatamodel `flattener` subdomain
// (ADR 0004/0009): src/flattener/{domain,application}.ts — converting nested
// objects/collections into a 2D table (port of
// libs/rust/metadatamodel/tests/flattener/main.rs, itself a port of
// go-metadatamodel/flattener's flatten_test.go), incl. single-cardinality
// fields/groups and writeToDestination. The case tables mirror the Rust ones,
// adapted to plain-object TS values (the Rust ReflectStruct rows become plain
// objects; cells are plain values compared with reflect `areEqual`).
//
// TS adaptation: the Rust flatten is async (boxed future, no IO) — the TS
// port is sync, so the tests call `flattener.flatten(...)` directly.

import { test } from "vitest";
import { TestReport, newTestTitle } from "@dyn-rt/test-support";
import { DynObject } from "@dyn-rt/manipulation";
import { areEqual } from "@dyn-rt/reflect";
import { assignDepths, FIELDS_KEY, props } from "../src/core/index.ts";
import type { MetadataModel } from "../src/core/index.ts";
import { Flattener } from "../src/flattener/index.ts";
import type { FlattenedTable } from "../src/flattener/index.ts";
import { renderStableString } from "../src/groupindex/index.ts";

/** Stamps the mandatory `group:depth` record (enforced at subdomain entry points). */
function stamped(model: MetadataModel): MetadataModel {
  assignDepths(model);
  return model;
}

// ---------------------------------------------------------------------------
// sample models (section:key props, fields-as-arrays, [*] templates)
// ---------------------------------------------------------------------------

/** A field/group entry in the model: an array whose first element is the
 * props entity map. */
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

/** The `group:fields[0]` map: field-name → field/group entry. */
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

function grpSingle(pathKey: string, name: string, fields: Array<[string, unknown[]]>): unknown[] {
  return [
    {
      [props.GROUP_PATH_KEY]: pathKey,
      [props.GROUP_NAME]: name,
      [props.GROUP_CARDINALITY]: "single",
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

function productModel(): MetadataModel {
  return {
    [props.GROUP_PATH_KEY]: "$",
    [props.GROUP_NAME]: "Product",
    [FIELDS_KEY]: [
      fieldsMap([
        ["ID", fldPrimary("$['group:fields'][*]['ID'][*]", "ID", "Number")],
        ["Name", fld("$['group:fields'][*]['Name'][*]", "Name", "Text")],
        ["Price", fld("$['group:fields'][*]['Price'][*]", "Price", "Number")],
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

/** User model with a single-cardinality Bio field. */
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

/** Employee model with a single-cardinality Profile group. */
function employeeSingleProfileModel(): MetadataModel {
  return {
    [props.GROUP_PATH_KEY]: "$",
    [props.GROUP_NAME]: "Employee",
    [FIELDS_KEY]: [
      fieldsMap([
        ["ID", fldPrimary("$['group:fields'][*]['ID'][*]", "ID", "Number")],
        ["Profile", grpSingle("$['group:fields'][*]['Profile'][*]", "Profile", [["Name", fld("$['group:fields'][*]['Profile'][*]['group:fields'][*]['Name'][*]", "Name", "Text")]])],
      ]),
    ],
  };
}

// ---------------------------------------------------------------------------
// source data (go's testdata.User/Product/Employee with slice fields, as plain
// objects — TS adaptation of the Rust ReflectStruct rows)
// ---------------------------------------------------------------------------

function userAlice(): unknown {
  return { ID: [101], Name: ["Alice"], Email: ["alice@example.com"] };
}

function employeeBob(): unknown {
  return {
    ID: [500],
    Skills: ["Go", "Rust"],
    Profile: [
      {
        Name: ["Bob"],
        Age: [30],
        Address: [{ Street: ["123 Tech Ln"], City: ["Silicon Valley"], ZipCode: ["94000"] }],
      },
    ],
  };
}

function products(): unknown {
  return [
    { ID: [1], Name: ["Laptop"], Price: [999.99] },
    { ID: [2], Name: ["Mouse"], Price: [25.5] },
  ];
}

function cartesianEmployees(): unknown {
  return [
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
  ];
}

function userWithBio(): unknown {
  return { ID: [7], Bio: true };
}

function employeeSingleProfile(): unknown {
  return { ID: [9], Profile: { Name: ["Solo"], Age: [], Address: [] } };
}

// ---------------------------------------------------------------------------
// expected-table helpers (cells are plain values, compared with areEqual)
// ---------------------------------------------------------------------------

/** A number field's whole value (array of numbers) as a cell. */
function cells(values: number[]): unknown {
  return values;
}

/** A string field's whole value (array of strings) as a cell. */
function strCells(values: string[]): unknown {
  return values;
}

/** Renders a table for failure messages (each cell via the groupindex
 * stable-string renderer). */
function renderTable(table: FlattenedTable): string {
  const rows = table.map((row) => `[${row.map((cell) => renderStableString(cell)).join(", ")}]`);
  return `[${rows.join(", ")}]`;
}

// ---------------------------------------------------------------------------
// cases
// ---------------------------------------------------------------------------

interface FlattenCase {
  testTitle?: string;
  model: () => MetadataModel;
  source: () => unknown;
  expected: FlattenedTable;
}

const flattenCases: FlattenCase[] = [
  // go case 1: simple flat user
  {
    testTitle: "simple user flattens to one row of array cells (go case 1)",
    model: userModel,
    source: userAlice,
    expected: [[cells([101]), strCells(["Alice"]), strCells(["alice@example.com"])]],
  },
  // go case 2: deep nested employee
  {
    testTitle: "deep nested employee flattens to one row, 7 columns (go case 2)",
    model: employeeModel,
    source: employeeBob,
    expected: [[cells([500]), strCells(["Bob"]), cells([30]), strCells(["123 Tech Ln"]), strCells(["Silicon Valley"]), strCells(["94000"]), strCells(["Go", "Rust"])]],
  },
  // go case 3: array of products
  {
    testTitle: "array of products flattens to one row per product (go case 3)",
    model: productModel,
    source: products,
    expected: [
      [cells([1]), strCells(["Laptop"]), [999.99]],
      [cells([2]), strCells(["Mouse"]), [25.5]],
    ],
  },
  // go case 5: cartesian product across profiles and addresses
  {
    testTitle: "multiple employees/profiles/addresses produce the cartesian product of 4 rows (go case 5)",
    model: employeeModel,
    source: cartesianEmployees,
    expected: [
      [cells([100]), strCells(["Dev"]), cells([30]), strCells(["Home St"]), strCells(["Nairobi"]), strCells(["00100"]), strCells(["Go"])],
      [cells([100]), strCells(["Dev"]), cells([30]), strCells(["Work Ave"]), strCells(["Westlands"]), strCells(["00200"]), strCells(["Go"])],
      [cells([200]), strCells(["Admin"]), cells([40]), strCells(["Office Rd"]), strCells(["Mombasa"]), strCells(["80100"]), strCells(["Management"])],
      [cells([200]), strCells(["Consultant"]), cells([35]), strCells(["Remote"]), strCells(["Eldoret"]), strCells(["30100"]), strCells(["Management"])],
    ],
  },
  // single-cardinality scalar field: the cell is the cloned scalar itself
  {
    testTitle: "single-cardinality field reads the scalar as the cell",
    model: userBioModel,
    source: userWithBio,
    expected: [[cells([7]), true]],
  },
  // single-cardinality group: no array branching, children read under the object
  {
    testTitle: "single-cardinality group flattens without branching (group [*] dropped)",
    model: employeeSingleProfileModel,
    source: employeeSingleProfile,
    expected: [[cells([9]), strCells(["Solo"])]],
  },
];

test("flatten_cases: objects/collections to 2D table (src/flattener)", () => {
  const report = new TestReport("flatten_cases", "flattener: objects/collections to 2D table (src/flattener)");
  for (const testCase of flattenCases) {
    report.beginCase(newTestTitle(testCase.testTitle));
    try {
      const model = stamped(testCase.model());
      const source = testCase.source();
      const flattener = Flattener.new(model);
      flattener.flatten(DynObject.readOnly(source));
      const got = flattener.to2d();
      if (!areEqual(got, testCase.expected)) {
        report.failCase(`table: expected ${renderTable(testCase.expected)}, got ${renderTable(got)}`);
      }
    } catch (err) {
      report.failCase(`failed: ${String(err)}`);
    }
  }
  report.finish();
});

test("write_to_destination_case: write_to_destination honors the unskipped column read order (src/flattener)", () => {
  const report = new TestReport("write_to_destination_case", "flattener writeToDestination honors the unskipped column read order (src/flattener)");
  report.beginCase(newTestTitle("products table writes into a pre-sized 2D destination"));
  try {
    const model = stamped(productModel());
    // plain-object source: the flattener clones the source values, so the
    // cells are the plain values and a 2D destination takes them as-is
    const source = [
      { ID: [1], Name: ["Laptop"], Price: [999.99] },
      { ID: [2], Name: ["Mouse"], Price: [25.5] },
    ];
    const flattener = Flattener.new(model);
    flattener.flatten(DynObject.readOnly(source));

    // pre-size the destination 2 rows x 3 cols
    // (TS adaptation: cells are written via the schema-free `set`, which
    // cannot replace a null slot with a container — the flattener zeroes a
    // kind-mismatched terminal slot to the cell's shape first, so the Rust
    // test's null pre-sizing works unchanged)
    const destination: unknown[][] = [
      [null, null, null],
      [null, null, null],
    ];
    flattener.writeToDestination(DynObject.new(destination));
    const expected = [
      [[1], ["Laptop"], [999.99]],
      [[2], ["Mouse"], [25.5]],
    ];
    if (!areEqual(destination, expected)) {
      report.failCase(`destination: expected ${renderTable(expected)}, got ${renderTable(destination as FlattenedTable)}`);
    }
  } catch (err) {
    report.failCase(`failed: ${String(err)}`);
  }
  report.finish();
});
