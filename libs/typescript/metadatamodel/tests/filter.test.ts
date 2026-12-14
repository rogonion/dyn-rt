// Data-driven suites for the metadatamodel `filter` subdomain
// (ADR 0004/0009): src/filter/{domain,application,conditions}.ts —
// evaluating query conditions (logical operators + per-field conditions)
// against a root sequence in source data, returning the excluded indexes
// (port of go-metadatamodel/filter's filter_data_test.go). Mirrors
// libs/rust/metadatamodel/tests/filter/main.rs: the Rust test's
// ReflectStruct rows become plain objects with array fields.

import { test } from "vitest";
import { TestReport, newTestTitle } from "@dyn-rt/test-support";
import { DynObject } from "@dyn-rt/manipulation";
import { assignDepths, FIELDS_KEY, props } from "../src/core/index.ts";
import type { EntityMap, MetadataModel } from "../src/core/index.ts";
import { DataFilter, condition, conditionProps, fieldType, query } from "../src/filter/index.ts";

/** Stamps the mandatory `group:depth` record (enforced at subdomain entry points). */
function stamped(model: MetadataModel): MetadataModel {
  assignDepths(model);
  return model;
}

// ---------------------------------------------------------------------------
// sample models (section:key props, fields-as-arrays, [*] templates)
// ---------------------------------------------------------------------------

function fld(pathKey: string, name: string, dataType: string): EntityMap[] {
  return [
    {
      [props.GROUP_PATH_KEY]: pathKey,
      [props.GROUP_NAME]: name,
      [props.FIELD_DATA_TYPE]: dataType,
    },
  ];
}

function grp(pathKey: string, name: string, fields: EntityMap): EntityMap[] {
  return [
    {
      [props.GROUP_PATH_KEY]: pathKey,
      [props.GROUP_NAME]: name,
      [FIELDS_KEY]: [fields],
    },
  ];
}

/** Product model with fields ID, Name, Price, Created. */
function productModel(): MetadataModel {
  return {
    [props.GROUP_PATH_KEY]: "$",
    [props.GROUP_NAME]: "Product",
    [FIELDS_KEY]: [
      {
        ID: fld("$['group:fields'][*]['ID'][*]", "ID", "Number"),
        Name: fld("$['group:fields'][*]['Name'][*]", "Name", "Text"),
        Price: fld("$['group:fields'][*]['Price'][*]", "Price", "Number"),
        Created: fld("$['group:fields'][*]['Created'][*]", "Created", "Timestamp"),
      },
    ],
  };
}

/** UserProfile model with fields Name, Age and nested group Address
 * (Street, City). */
function userProfileModel(): MetadataModel {
  return {
    [props.GROUP_PATH_KEY]: "$",
    [props.GROUP_NAME]: "UserProfile",
    [FIELDS_KEY]: [
      {
        Name: fld("$['group:fields'][*]['Name'][*]", "Name", "Text"),
        Age: fld("$['group:fields'][*]['Age'][*]", "Age", "Number"),
        Address: grp("$['group:fields'][*]['Address'][*]", "Address", {
          Street: fld("$['group:fields'][*]['Address'][*]['group:fields'][*]['Street'][*]", "Street", "Text"),
          City: fld("$['group:fields'][*]['Address'][*]['group:fields'][*]['City'][*]", "City", "Text"),
        }),
      },
    ],
  };
}

// ---------------------------------------------------------------------------
// query condition builders (query documents are entity maps, like the model)
// ---------------------------------------------------------------------------

/** A `"key" => value` map from entries (the map stored under a query key). */
function entriesMap(entries: Array<[string, EntityMap]>): EntityMap {
  const map: EntityMap = {};
  for (const [key, value] of entries) {
    map[key] = value;
  }
  return map;
}

function qLogical(operator: string, negate: boolean, conditionsList: EntityMap[]): EntityMap {
  return {
    [query.TYPE]: query.TYPE_LOGICAL_OPERATOR,
    [query.LOGICAL_OPERATOR]: operator,
    [query.NEGATE]: negate,
    [query.VALUE]: conditionsList,
  };
}

function qFieldGroup(negate: boolean, entries: Array<[string, EntityMap]>): EntityMap {
  return {
    [query.TYPE]: query.TYPE_FIELD_GROUP,
    [query.NEGATE]: negate,
    [query.VALUE]: entriesMap(entries),
  };
}

function conditions(entries: Array<[string, EntityMap]>): EntityMap {
  return entriesMap(entries);
}

function numberCondValue(value: number): EntityMap {
  return {
    [conditionProps.ASSUMED_FIELD_TYPE]: fieldType.NUMBER,
    [conditionProps.VALUE]: value,
  };
}

function textCond(name: string, value: string): EntityMap {
  return conditions([
    [
      name,
      {
        [conditionProps.ASSUMED_FIELD_TYPE]: fieldType.TEXT,
        [conditionProps.VALUE]: value,
      },
    ],
  ]);
}

// ---------------------------------------------------------------------------
// source data (go's testdata.Product / testdata.UserProfile with slice
// fields, since model cardinality defaults to array)
// ---------------------------------------------------------------------------

function products(): unknown {
  return [
    { ID: [0], Name: ["Product 0"], Price: [11.0], Created: ["2023-05-01T10:00:00Z"] },
    { ID: [1], Name: ["Product 1"], Price: [], Created: ["2024-06-01T10:00:00Z"] },
    { ID: [2], Name: ["Product 2"], Price: [], Created: ["2025-01-15T08:30:00Z"] },
    { ID: [3], Name: ["Product 3"], Price: [], Created: ["2022-12-31T23:59:59Z"] },
  ];
}

function userProfiles(): unknown {
  return [
    { Name: ["User 0"], Age: [10], Address: [{ Street: ["Street 1"], City: ["City 1"] }] },
    { Name: ["User 2"], Age: [20], Address: [{ Street: ["Street 2"], City: ["City 2"] }] },
    {
      Name: ["User 3"],
      Age: [30],
      Address: [
        { Street: ["Street 3"], City: ["City 3"] },
        { Street: ["Street 4"], City: ["City 4"] },
      ],
    },
  ];
}

// ---------------------------------------------------------------------------
// cases (port of go's filterDataTestData)
// ---------------------------------------------------------------------------

interface FilterCase {
  testTitle?: string;
  source: () => unknown;
  model: () => MetadataModel;
  query: EntityMap;
  rootJsonPathKey: string;
  rootJsonPathToValue: string;
  expectedExclude: number[];
  expectError?: string;
  silenceErrors: boolean;
}

const ID_KEY = "$['group:fields'][*]['ID'][*]";
const NAME_KEY = "$['group:fields'][*]['Name'][*]";
const CREATED_KEY = "$['group:fields'][*]['Created'][*]";
const ADDRESS_KEY = "$['group:fields'][*]['Address'][*]";
const CITY_KEY = "$['group:fields'][*]['Address'][*]['group:fields'][*]['City'][*]";

const filterCases: FilterCase[] = [
  {
    // go case 1: Product model, AND(ID > 0 AND ID < 3, Name EndsWith "2")
    testTitle: "Product model: AND(ID>0 AND ID<3, Name EndsWith 2) excludes [0,1,3] (go case 1)",
    source: products,
    model: productModel,
    query: qLogical(query.AND, false, [
      qFieldGroup(false, [
        [
          ID_KEY,
          conditions([
            [condition.GREATER_THAN, numberCondValue(0)],
            [condition.LESS_THAN, numberCondValue(3)],
          ]),
        ],
      ]),
      qFieldGroup(false, [[NAME_KEY, textCond(condition.ENDS_WITH, "2")]]),
    ]),
    rootJsonPathKey: "",
    rootJsonPathToValue: "",
    expectedExclude: [0, 1, 3],
    silenceErrors: false,
  },
  {
    // go case 2: UserProfile model, OR(Address NoOfEntriesGreaterThan 1, Address.City BeginsWith "Streete")
    testTitle: "UserProfile model: OR(Address NoOfEntriesGreaterThan 1, City BeginsWith 'Streete') excludes all (go case 2)",
    source: userProfiles,
    model: userProfileModel,
    query: qLogical(query.OR, false, [
      qFieldGroup(false, [[ADDRESS_KEY, conditions([[condition.NO_OF_ENTRIES_GREATER_THAN, { [conditionProps.VALUE]: 1 }]])]]),
      qFieldGroup(false, [[CITY_KEY, textCond(condition.BEGINS_WITH, "Streete")]]),
    ]),
    rootJsonPathKey: "",
    rootJsonPathToValue: "",
    expectedExclude: [0, 1, 2],
    silenceErrors: false,
  },
  {
    // go case 3: focus on Address of profile at index 2, negated BeginsWith "City 4"
    testTitle: "UserProfile focus on $[2].Address, negated City BeginsWith 'City 4' excludes [1] (go case 3)",
    source: userProfiles,
    model: userProfileModel,
    query: qFieldGroup(true, [[CITY_KEY, textCond(condition.BEGINS_WITH, "City 4")]]),
    rootJsonPathKey: ADDRESS_KEY,
    rootJsonPathToValue: "$[2].Address",
    expectedExclude: [1],
    silenceErrors: false,
  },
  {
    // timestamp condition: Created GreaterThan 2024-01-01 (yyyy-mm-dd)
    testTitle: "timestamp condition: Created > 2024-01-01 (yyyy-mm-dd) excludes [0,3]",
    source: products,
    model: productModel,
    query: qFieldGroup(false, [
      [
        CREATED_KEY,
        conditions([
          [
            condition.GREATER_THAN,
            {
              [conditionProps.ASSUMED_FIELD_TYPE]: fieldType.TIMESTAMP,
              [conditionProps.DATE_TIME_FORMAT]: "yyyy-mm-dd",
              [conditionProps.VALUE]: "2024-01-01T00:00:00Z",
            },
          ],
        ]),
      ],
    ]),
    rootJsonPathKey: "",
    rootJsonPathToValue: "",
    expectedExclude: [0, 3],
    silenceErrors: false,
  },
  {
    // text condition with Values array + CaseInsensitive
    testTitle: "text EqualTo with Values array, case-insensitive, excludes [0,2]",
    source: products,
    model: productModel,
    query: qFieldGroup(false, [
      [
        NAME_KEY,
        conditions([
          [
            condition.EQUAL_TO,
            {
              [conditionProps.ASSUMED_FIELD_TYPE]: fieldType.TEXT,
              [conditionProps.CASE_INSENSITIVE]: true,
              [conditionProps.VALUES]: ["product 1", "PRODUCT 3"],
            },
          ],
        ]),
      ],
    ]),
    rootJsonPathKey: "",
    rootJsonPathToValue: "",
    expectedExclude: [0, 2],
    silenceErrors: false,
  },
  {
    // unknown query condition type is an error (or false when silenced)
    testTitle: "unknown query condition type errors",
    source: products,
    model: productModel,
    query: { [query.TYPE]: "Nope" },
    rootJsonPathKey: "",
    rootJsonPathToValue: "",
    expectedExclude: [],
    expectError: "unknown query condition type",
    silenceErrors: false,
  },
  {
    testTitle: "silenced errors make the condition false, excluding all",
    source: products,
    model: productModel,
    query: { [query.TYPE]: "Nope" },
    rootJsonPathKey: "",
    rootJsonPathToValue: "",
    expectedExclude: [0, 1, 2, 3],
    silenceErrors: true,
  },
];

test("filter_data_cases: filter DataFilter query-condition evaluation (src/filter)", () => {
  const report = new TestReport("filter_data_cases", "filter DataFilter query-condition evaluation (src/filter)");
  for (const testCase of filterCases) {
    report.beginCase(newTestTitle(testCase.testTitle));
    try {
      const source = testCase.source();
      const model = stamped(testCase.model());
      const dataFilter = DataFilter.new(DynObject.readOnly(source), model);
      dataFilter.silenceErrors = testCase.silenceErrors;
      let exclude: number[];
      try {
        exclude = dataFilter.filter(testCase.query, testCase.rootJsonPathKey, testCase.rootJsonPathToValue);
      } catch (err) {
        if (testCase.expectError !== undefined && String(err).includes(testCase.expectError)) {
          continue; // expected error
        }
        report.failCase(`unexpected error: ${String(err)}`);
        continue;
      }
      if (testCase.expectError !== undefined) {
        report.failCase(`expected error containing ${JSON.stringify(testCase.expectError)}, got Ok(${JSON.stringify(exclude)})`);
        continue;
      }
      if (JSON.stringify(exclude) !== JSON.stringify(testCase.expectedExclude)) {
        report.failCase(`exclude indexes: expected ${JSON.stringify(testCase.expectedExclude)}, got ${JSON.stringify(exclude)}`);
      }
    } catch (err) {
      report.failCase(`unexpected error: ${String(err)}`);
    }
  }
  report.finish();
});
