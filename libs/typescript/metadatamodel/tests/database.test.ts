// Data-driven suites for the metadatamodel `database` subdomain
// (ADR 0004/0009): src/database/{domain,application}.ts — extraction of a
// table collection's columns (`getColumnFields`, port of go's
// GetColumnFields) and get/set/delete of field values in source data
// through those columns (`FieldValue`, port of go's FieldValue). Mirrors
// libs/rust/metadatamodel/tests/database/main.rs: the Rust test's
// ReflectStruct source rows become plain objects with array fields.

import { test } from "vitest";
import { TestReport, newTestTitle } from "@dyn-rt/test-support";
import { DynObject, areEqual } from "@dyn-rt/manipulation";
import { assignDepths, FIELDS_KEY, props } from "../src/core/index.ts";
import type { EntityMap, MetadataModel } from "../src/core/index.ts";
import { FieldValue, getColumnFields } from "../src/database/index.ts";
import type { GetColumnFieldsOptions } from "../src/database/index.ts";
import { PropMatch } from "../src/fieldcolumns/index.ts";
import { renderStableString } from "../src/groupindex/index.ts";

/** Stamps the mandatory `group:depth` record (enforced at subdomain entry points). */
function stamped(model: MetadataModel): MetadataModel {
  assignDepths(model);
  return model;
}

// ---------------------------------------------------------------------------
// sample models (port of go-metadatamodel/testdata Product/Employee models,
// with the section:key property names and fields-as-arrays)
// ---------------------------------------------------------------------------

/**
 * A field entry: array whose first element is the props entity map,
 * carrying the db:* properties like go's testdata models.
 */
function dbField(pathKey: string, name: string, column: string, uid: string, depth: number, table: string, primary: boolean): EntityMap[] {
  const entry: EntityMap = {
    [props.GROUP_PATH_KEY]: pathKey,
    [props.GROUP_NAME]: name,
    [props.DB_TABLE_COLLECTION_UID]: uid,
    [props.DB_JOIN_DEPTH]: depth,
    [props.DB_TABLE_COLLECTION_NAME]: table,
    [props.DB_COLUMN_NAME]: column,
  };
  if (primary) {
    entry[props.GROUP_IS_PRIMARY_KEY] = true;
  }
  return [entry];
}

/** A group entry (array with props entity map) holding nested fields. */
function dbGroup(pathKey: string, name: string, uid: string, depth: number, table: string, fields: EntityMap): EntityMap[] {
  return [
    {
      [props.GROUP_PATH_KEY]: pathKey,
      [props.GROUP_NAME]: name,
      [props.DB_TABLE_COLLECTION_UID]: uid,
      [props.DB_JOIN_DEPTH]: depth,
      [props.DB_TABLE_COLLECTION_NAME]: table,
      [FIELDS_KEY]: [fields],
    },
  ];
}

/** Root group "Product" (uid Product, join depth 0) with fields ID, Name,
 * Price — port of go's testdata.ProductMetadataModel. */
function productModel(): MetadataModel {
  return {
    [props.GROUP_PATH_KEY]: "$",
    [props.GROUP_NAME]: "Product",
    [props.DB_TABLE_COLLECTION_UID]: "Product",
    [props.DB_JOIN_DEPTH]: 0,
    [props.DB_TABLE_COLLECTION_NAME]: "Product",
    [FIELDS_KEY]: [
      {
        ID: dbField("$['group:fields'][*]['ID'][*]", "ID", "ID", "Product", 0, "Product", true),
        Name: dbField("$['group:fields'][*]['Name'][*]", "Name", "Name", "Product", 0, "Product", false),
        Price: dbField("$['group:fields'][*]['Price'][*]", "Price", "Price", "Product", 0, "Product", false),
      },
    ],
  };
}

/** Root group "Employee" (uid Employee, join depth 0) with field ID and a
 * nested group "Profile" (uid Profile, join depth 1) holding Age and Bio —
 * port of go's testdata.EmployeeMetadataModel. */
function employeeModel(): MetadataModel {
  return {
    [props.GROUP_PATH_KEY]: "$",
    [props.GROUP_NAME]: "Employee",
    [props.DB_TABLE_COLLECTION_UID]: "Employee",
    [props.DB_JOIN_DEPTH]: 0,
    [props.DB_TABLE_COLLECTION_NAME]: "Employee",
    [FIELDS_KEY]: [
      {
        ID: dbField("$['group:fields'][*]['ID'][*]", "ID", "ID", "Employee", 0, "Employee", true),
        Profile: dbGroup("$['group:fields'][*]['Profile'][*]", "Profile", "Profile", 1, "Profile", {
          Age: dbField("$['group:fields'][*]['Profile'][*]['group:fields'][*]['Age'][*]", "Age", "Age", "Profile", 1, "Profile", false),
          Bio: dbField("$['group:fields'][*]['Profile'][*]['group:fields'][*]['Bio'][*]", "Bio", "Bio", "Profile", 1, "Profile", false),
        }),
      },
    ],
  };
}

/** Small model whose field has no db:column_name. */
function noColumnNameModel(): MetadataModel {
  return {
    [props.GROUP_PATH_KEY]: "$",
    [props.GROUP_NAME]: "Broken",
    [props.DB_TABLE_COLLECTION_UID]: "Broken",
    [FIELDS_KEY]: [
      {
        A: [
          {
            [props.GROUP_PATH_KEY]: "$['group:fields'][*]['A'][*]",
            [props.GROUP_NAME]: "A",
            [props.DB_TABLE_COLLECTION_UID]: "Broken",
          },
        ],
      },
    ],
  };
}

/** Small model with two fields sharing one db:column_name. */
function duplicateColumnModel(): MetadataModel {
  return {
    [props.GROUP_PATH_KEY]: "$",
    [props.GROUP_NAME]: "Dup",
    [props.DB_TABLE_COLLECTION_UID]: "Dup",
    [FIELDS_KEY]: [
      {
        A: dbField("$['group:fields'][*]['A'][*]", "A", "Dup", "Dup", 0, "Dup", false),
        B: dbField("$['group:fields'][*]['B'][*]", "B", "Dup", "Dup", 0, "Dup", false),
      },
    ],
  };
}

// ---------------------------------------------------------------------------
// get_column_fields cases
// ---------------------------------------------------------------------------

function uidOptions(uid: string): GetColumnFieldsOptions {
  return { tableCollectionUid: uid };
}

function depthNameOptions(depth: number, name: string): GetColumnFieldsOptions {
  return { joinDepth: depth, tableCollectionName: name };
}

interface GetColumnFieldsCase {
  testTitle?: string;
  model: () => MetadataModel;
  options: GetColumnFieldsOptions;
  /** expected column RowKeys in read order, each with the field's path_key */
  expected?: Array<[string, string]>;
  expectError?: string;
}

const PRODUCT_COLUMNS: Array<[string, string]> = [
  ["'1.ID'", "$['group:fields'][*]['ID'][*]"],
  ["'1.Name'", "$['group:fields'][*]['Name'][*]"],
  ["'1.Price'", "$['group:fields'][*]['Price'][*]"],
];

const PROFILE_COLUMNS: Array<[string, string]> = [
  ["'2.Age'", "$['group:fields'][*]['Profile'][*]['group:fields'][*]['Age'][*]"],
  ["'2.Bio'", "$['group:fields'][*]['Profile'][*]['group:fields'][*]['Bio'][*]"],
];

const getColumnFieldsCases: GetColumnFieldsCase[] = [
  { testTitle: "Product model by table_collection_uid", model: productModel, options: uidOptions("Product"), expected: PRODUCT_COLUMNS },
  { testTitle: "Product model by join_depth 0 + table_collection_name", model: productModel, options: depthNameOptions(0, "Product"), expected: PRODUCT_COLUMNS },
  {
    testTitle: "Employee model by uid Employee collects only root fields (groups not collected)",
    model: employeeModel,
    options: uidOptions("Employee"),
    expected: [["'1.ID'", "$['group:fields'][*]['ID'][*]"]],
  },
  { testTitle: "Employee model by uid Profile collects nested group fields", model: employeeModel, options: uidOptions("Profile"), expected: PROFILE_COLUMNS },
  { testTitle: "Employee model by join_depth 1 + name Profile", model: employeeModel, options: depthNameOptions(1, "Profile"), expected: PROFILE_COLUMNS },
  {
    testTitle: "Employee model uid Profile with add db:column_name=Age collects only Age",
    model: employeeModel,
    options: { tableCollectionUid: "Profile", add: new PropMatch([[props.DB_COLUMN_NAME, "Age"]]) },
    expected: [["'2.Age'", "$['group:fields'][*]['Profile'][*]['group:fields'][*]['Age'][*]"]],
  },
  {
    testTitle: "Employee model uid Profile with skip group:name=Bio skips Bio",
    model: employeeModel,
    options: { tableCollectionUid: "Profile", skip: new PropMatch([[props.GROUP_NAME, "Bio"]]) },
    expected: [["'2.Age'", "$['group:fields'][*]['Profile'][*]['group:fields'][*]['Age'][*]"]],
  },
  { testTitle: "no uid and no join_depth+name is an error", model: productModel, options: {}, expectError: "is required" },
  { testTitle: "field without db:column_name is an error", model: noColumnNameModel, options: uidOptions("Broken"), expectError: "db:column_name not found" },
  { testTitle: "duplicate db:column_name is an error", model: duplicateColumnModel, options: uidOptions("Dup"), expectError: "duplicate db:column_name" },
];

test("get_column_fields_cases: database get_column_fields (src/database/application.ts)", () => {
  const report = new TestReport("get_column_fields_cases", "database get_column_fields (src/database/application.ts)");
  for (const testCase of getColumnFieldsCases) {
    report.beginCase(newTestTitle(testCase.testTitle));
    try {
      const model = stamped(testCase.model());
      let fields;
      try {
        fields = getColumnFields(model, testCase.options);
      } catch (err) {
        if (testCase.expectError !== undefined && String(err).includes(testCase.expectError)) {
          continue; // expected error
        }
        report.failCase(`unexpected error: ${String(err)}`);
        continue;
      }
      if (testCase.expectError !== undefined) {
        report.failCase(`expected error containing ${JSON.stringify(testCase.expectError)}, got Ok`);
        continue;
      }
      const expected = testCase.expected ?? [];
      const gotOrder = fields.readOrder;
      const expectedOrder = expected.map(([key]) => key);
      if (JSON.stringify(gotOrder) !== JSON.stringify(expectedOrder)) {
        report.failCase(`read_order: expected ${JSON.stringify(expectedOrder)}, got ${JSON.stringify(gotOrder)}`);
      }
      for (const [key, pathKey] of expected) {
        const columnProps = fields.get(key);
        if (columnProps === undefined) {
          report.failCase(`column ${key}: missing`);
          continue;
        }
        const gotKey = (columnProps[props.GROUP_PATH_KEY] as string | undefined) ?? "<missing>";
        if (gotKey !== pathKey) {
          report.failCase(`column ${key}: path_key expected ${JSON.stringify(pathKey)}, got ${JSON.stringify(gotKey)}`);
        }
      }
    } catch (err) {
      report.failCase(`unexpected error: ${String(err)}`);
    }
  }
  report.finish();
});

// ---------------------------------------------------------------------------
// field value cases (port of go's field_value_test.go, on plain objects
// with array fields like go's testdata.Product/Employee)
// ---------------------------------------------------------------------------

type ProductRow = { ID: number[]; Name: string[]; Price: number[] };
type ProfileRow = { Age: number[]; Bio: string[] };
type EmployeeRow = { ID: number[]; Profile: ProfileRow[] };

// TS adaptation: the Rust test's `Vec<T>` fields start empty and grow with
// the element type's zero value when `set` expands them; TS arrays carry no
// static element type (manipulation creates a `null` slot instead, which a
// scalar then cannot apply onto). So the TS sources pre-seed the target
// slots with zero values of the right concrete type — the set/get/delete
// outcomes are the same as the Rust original.
function productWithId(): ProductRow {
  return { ID: [1], Name: [""], Price: [0] };
}
function productWithPrice(): ProductRow {
  return { ID: [1], Name: [""], Price: [0] };
}
function productWithTwinkies(): ProductRow {
  return { ID: [1], Name: ["Twinkies"], Price: [0] };
}
function productPriceDeleted(): ProductRow {
  return { ID: [1], Name: [""], Price: [] };
}
function employeeWithEmptyProfile(): EmployeeRow {
  return { ID: [1], Profile: [{ Age: [0], Bio: [""] }] };
}
function employeeWithAge16(): EmployeeRow {
  return { ID: [1], Profile: [{ Age: [16], Bio: [""] }] };
}
function productsVecWithId7(): ProductRow[] {
  return [{ ID: [7], Name: [""], Price: [0] }];
}
function nameMetaValue(): unknown {
  return { Name: [{ x: { y: 5 } }] };
}

type FieldValueOp =
  | { kind: "get"; column: string; suffix: string; indices: number[]; expectedCount: number; expected: unknown }
  | { kind: "set"; column: string; value: unknown; suffix: string; indices: number[]; expectedCount: number; expectedSource: () => unknown }
  | { kind: "delete"; column: string; suffix: string; indices: number[]; expectedCount: number; expectedSource: () => unknown }
  | { kind: "getUnknownColumn"; column: string };

interface FieldValueCase {
  testTitle?: string;
  model: () => MetadataModel;
  options: GetColumnFieldsOptions;
  source: () => unknown;
  op: FieldValueOp;
}

const fieldValueCases: FieldValueCase[] = [
  {
    testTitle: "get ID on Product returns the stored value (go FieldValueOnProduct Get)",
    model: productModel,
    options: depthNameOptions(0, "Product"),
    source: productWithId,
    op: { kind: "get", column: "'1.ID'", suffix: "", indices: [], expectedCount: 1, expected: 1 },
  },
  {
    testTitle: "set Name on Product inserts the value (go FieldValueOnProduct Set)",
    model: productModel,
    options: depthNameOptions(0, "Product"),
    source: productWithId,
    op: { kind: "set", column: "'1.Name'", value: "Twinkies", suffix: "", indices: [], expectedCount: 1, expectedSource: productWithTwinkies },
  },
  {
    testTitle: "delete Price on Product empties the value (go FieldValueOnProduct Delete)",
    model: productModel,
    options: depthNameOptions(0, "Product"),
    source: productWithPrice,
    op: { kind: "delete", column: "'1.Price'", suffix: "", indices: [], expectedCount: 1, expectedSource: productPriceDeleted },
  },
  {
    testTitle: "set Age on Employee's nested Profile (go FieldValueOnEmployee Set)",
    model: employeeModel,
    options: depthNameOptions(1, "Profile"),
    source: employeeWithEmptyProfile,
    op: { kind: "set", column: "'2.Age'", value: 16, suffix: "", indices: [], expectedCount: 1, expectedSource: employeeWithAge16 },
  },
  {
    testTitle: "get ID on a Vec<Product> source addresses the root entry first",
    model: productModel,
    options: uidOptions("Product"),
    source: productsVecWithId7,
    op: { kind: "get", column: "'1.ID'", suffix: "", indices: [0], expectedCount: 1, expected: 7 },
  },
  {
    testTitle: "get with a suffix path appends to the field's data path",
    model: productModel,
    options: uidOptions("Product"),
    source: nameMetaValue,
    op: { kind: "get", column: "'1.Name'", suffix: "x.y", indices: [], expectedCount: 1, expected: 5 },
  },
  {
    testTitle: "get with an unknown row key is an error",
    model: productModel,
    options: uidOptions("Product"),
    source: productWithId,
    op: { kind: "getUnknownColumn", column: "'9.Nope'" },
  },
];

test("field_value_cases: database FieldValue get/set/delete (src/database/application.ts)", () => {
  const report = new TestReport("field_value_cases", "database FieldValue get/set/delete (src/database/application.ts)");
  for (const testCase of fieldValueCases) {
    report.beginCase(newTestTitle(testCase.testTitle));
    try {
      const model = stamped(testCase.model());
      let columnFields;
      try {
        columnFields = getColumnFields(model, testCase.options);
      } catch (err) {
        report.failCase(`get_column_fields failed: ${String(err)}`);
        continue;
      }
      const source = testCase.source();
      const fieldValue = FieldValue.new(DynObject.new(source), columnFields);
      const op = testCase.op;
      if (op.kind === "get") {
        try {
          const found = fieldValue.get(op.column, op.suffix, op.indices);
          if (found.length !== op.expectedCount) {
            report.failCase(`count: expected ${op.expectedCount}, got ${found.length}`);
          } else if (found.length > 0 && !areEqual(found[0], op.expected)) {
            report.failCase(`value: expected ${renderStableString(op.expected)}, got ${renderStableString(found[0])}`);
          }
        } catch (err) {
          report.failCase(`get failed: ${String(err)}`);
        }
      } else if (op.kind === "set") {
        try {
          const count = fieldValue.set(op.column, op.value, op.suffix, op.indices);
          if (count !== op.expectedCount) {
            report.failCase(`count: expected ${op.expectedCount}, got ${count}`);
          }
        } catch (err) {
          report.failCase(`set failed: ${String(err)}`);
        }
        const expected = op.expectedSource();
        if (!areEqual(source, expected)) {
          report.failCase(`source: expected ${renderStableString(expected)}, got ${renderStableString(source)}`);
        }
      } else if (op.kind === "delete") {
        try {
          const count = fieldValue.delete(op.column, op.suffix, op.indices);
          if (count !== op.expectedCount) {
            report.failCase(`count: expected ${op.expectedCount}, got ${count}`);
          }
        } catch (err) {
          report.failCase(`delete failed: ${String(err)}`);
        }
        const expected = op.expectedSource();
        if (!areEqual(source, expected)) {
          report.failCase(`source: expected ${renderStableString(expected)}, got ${renderStableString(source)}`);
        }
      } else {
        try {
          fieldValue.get(op.column, "", []);
          report.failCase("expected an error but got Ok");
        } catch (err) {
          if (!String(err).includes("not found")) {
            report.failCase(`unexpected error: ${String(err)}`);
          }
        }
      }
    } catch (err) {
      report.failCase(`unexpected error: ${String(err)}`);
    }
  }
  report.finish();
});
