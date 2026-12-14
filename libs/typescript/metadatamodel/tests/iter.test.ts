// Data-driven suites for the metadatamodel `iter` subdomain
// (ADR 0004/0009): src/iter/{domain,application}.ts — recursive for_each /
// filter / map walks over the model's fields/groups (port of
// go-metadatamodel/iter, whose tests use a UserInformation model with a
// nested Details group). Mirrors
// libs/rust/metadatamodel/tests/iter/main.rs, adapted to plain objects.

import { test } from "vitest";
import { TestReport, newTestTitle } from "@dyn-rt/test-support";
import { areEqual } from "@dyn-rt/manipulation";
import { reflectClone, scalarString } from "@dyn-rt/reflect";
import { FIELDS_KEY, assignDepths, fieldsOf, isGroup, prop, props, propsOf, setProp } from "../src/core/index.ts";
import type { EntityMap, MetadataModel } from "../src/core/index.ts";
import { FilterDecision, Visit, filter, forEach, map } from "../src/iter/index.ts";

/** Stamps the mandatory `group:depth` record (enforced at subdomain entry points). */
function stamped(model: MetadataModel): MetadataModel {
  assignDepths(model);
  return model;
}

// ---------------------------------------------------------------------------
// sample model (port of go iter's UserInformationMetadataModel, with
// section:key props and fields-as-arrays)
// ---------------------------------------------------------------------------

/** A field/group ENTRY: the array whose first element is the props map. */
function fld(pathKey: string, name: string, dataType: string): EntityMap[] {
  return [
    {
      [props.GROUP_PATH_KEY]: pathKey,
      [props.GROUP_NAME]: name,
      [props.FIELD_DATA_TYPE]: dataType,
    },
  ];
}

function fldPrimary(pathKey: string, name: string, dataType: string): EntityMap[] {
  return [
    {
      [props.GROUP_PATH_KEY]: pathKey,
      [props.GROUP_NAME]: name,
      [props.FIELD_DATA_TYPE]: dataType,
      [props.GROUP_IS_PRIMARY_KEY]: true,
    },
  ];
}

function fldDepth(pathKey: string, name: string, dataType: string, depth: number): EntityMap[] {
  return [
    {
      [props.GROUP_PATH_KEY]: pathKey,
      [props.GROUP_NAME]: name,
      [props.FIELD_DATA_TYPE]: dataType,
      [props.DB_JOIN_DEPTH]: depth,
    },
  ];
}

/** The `group:fields[0]` map: field name → entry (array of props). */
function fieldsMap(fields: Array<[string, EntityMap[]]>): EntityMap {
  const map: EntityMap = {};
  for (const [key, entry] of fields) {
    map[key] = entry;
  }
  return map;
}

function strArray(items: string[]): string[] {
  return [...items];
}

function grp(pathKey: string, name: string, fields: Array<[string, EntityMap[]]>, order: string[]): EntityMap[] {
  return [
    {
      [props.GROUP_PATH_KEY]: pathKey,
      [props.GROUP_NAME]: name,
      [FIELDS_KEY]: [fieldsMap(fields)],
      [props.GROUP_READ_ORDER_OF_FIELDS]: strArray(order),
    },
  ];
}

/** Root group "Root Group" with fields ID, Name and nested group Details
 * (City, ZipCode) — port of go iter's UserInformationMetadataModel. */
function userInformationModel(): MetadataModel {
  return {
    [props.GROUP_PATH_KEY]: "$",
    [props.GROUP_NAME]: "Root Group",
    [FIELDS_KEY]: [
      fieldsMap([
        ["ID", fldPrimary("$['group:fields'][*]['ID'][*]", "Primary ID", "Text")],
        ["Name", fld("$['group:fields'][*]['Name'][*]", "User Name", "Text")],
        [
          "Details",
          grp(
            "$['group:fields'][*]['Details'][*]",
            "Address Details",
            [
              ["City", fldDepth("$['group:fields'][*]['Details'][*]['group:fields'][*]['City'][*]", "City Name", "Text", 1)],
              ["ZipCode", fldDepth("$['group:fields'][*]['Details'][*]['group:fields'][*]['ZipCode'][*]", "Postal Code", "Number", 1)],
            ],
            ["City", "ZipCode"],
          ),
        ],
      ]),
    ],
    [props.GROUP_READ_ORDER_OF_FIELDS]: strArray(["ID", "Name", "Details"]),
  };
}

/** The model after removing fields whose name ends with "Name" (go filter
 * test case 2): root keeps ID + Details, Details keeps ZipCode. */
function filteredNoNameSuffix(): MetadataModel {
  return {
    [props.GROUP_PATH_KEY]: "$",
    [props.GROUP_NAME]: "Root Group",
    [FIELDS_KEY]: [
      fieldsMap([
        ["ID", fldPrimary("$['group:fields'][*]['ID'][*]", "Primary ID", "Text")],
        [
          "Details",
          grp(
            "$['group:fields'][*]['Details'][*]",
            "Address Details",
            [["ZipCode", fldDepth("$['group:fields'][*]['Details'][*]['group:fields'][*]['ZipCode'][*]", "Postal Code", "Number", 1)]],
            ["ZipCode"],
          ),
        ],
      ]),
    ],
    [props.GROUP_READ_ORDER_OF_FIELDS]: strArray(["ID", "Details"]),
  };
}

/** The model after removing all groups (go filter test case 3). */
function filteredNoGroups(): MetadataModel {
  return {
    [props.GROUP_PATH_KEY]: "$",
    [props.GROUP_NAME]: "Root Group",
    [FIELDS_KEY]: [
      fieldsMap([
        ["ID", fldPrimary("$['group:fields'][*]['ID'][*]", "Primary ID", "Text")],
        ["Name", fld("$['group:fields'][*]['Name'][*]", "User Name", "Text")],
      ]),
    ],
    [props.GROUP_READ_ORDER_OF_FIELDS]: strArray(["ID", "Name"]),
  };
}

/** The model after appending " Found" to names ending with "Name" (go map
 * test case 2). */
function mappedNameSuffixFound(): MetadataModel {
  return {
    [props.GROUP_PATH_KEY]: "$",
    [props.GROUP_NAME]: "Root Group",
    [FIELDS_KEY]: [
      fieldsMap([
        ["ID", fldPrimary("$['group:fields'][*]['ID'][*]", "Primary ID", "Text")],
        ["Name", fld("$['group:fields'][*]['Name'][*]", "User Name Found", "Text")],
        [
          "Details",
          grp(
            "$['group:fields'][*]['Details'][*]",
            "Address Details",
            [
              ["City", fldDepth("$['group:fields'][*]['Details'][*]['group:fields'][*]['City'][*]", "City Name Found", "Text", 1)],
              ["ZipCode", fldDepth("$['group:fields'][*]['Details'][*]['group:fields'][*]['ZipCode'][*]", "Postal Code", "Number", 1)],
            ],
            ["City", "ZipCode"],
          ),
        ],
      ]),
    ],
    [props.GROUP_READ_ORDER_OF_FIELDS]: strArray(["ID", "Name", "Details"]),
  };
}

/** The model after appending " Found" to group names (go map test case 3). */
function mappedGroupNameFound(): MetadataModel {
  const model = stamped(userInformationModel());
  const details = fieldsOf(model)["Details"];
  if (details !== undefined) {
    setProp(propsOf(details), props.GROUP_NAME, "Address Details Found");
  }
  return model;
}

// ---------------------------------------------------------------------------
// cases
// ---------------------------------------------------------------------------

type IterOp =
  | { kind: "forEachCount"; expected: number }
  | { kind: "forEachTerminateAfter"; n: number; expected: number }
  | { kind: "forEachSkipGroups"; expected: number }
  | { kind: "forEachNames"; expected: string[] }
  | { kind: "filter"; remove: "none" | "nameSuffix" | "groups"; expected: () => MetadataModel }
  | { kind: "map"; rename: "none" | "nameSuffixFound" | "groupNameFound"; expected: () => MetadataModel };

interface IterCase {
  testTitle?: string;
  op: IterOp;
}

/**
 * The props of `fieldProps` with `group:name` appended with `suffix` — helper
 * for the map callbacks; returns the new ENTRY (array with the props).
 */
function renamedEntry(fieldProps: EntityMap, suffix: string): unknown {
  const newProps = reflectClone(fieldProps) as EntityMap;
  const name = scalarString(prop(fieldProps, props.GROUP_NAME));
  if (name !== undefined) {
    setProp(newProps, props.GROUP_NAME, `${name}${suffix}`);
  }
  return [newProps];
}

/** Rebuilds the entry (array with the props) unchanged — the map callback's
 * "keep as-is" return. */
function propsEntry(fieldProps: EntityMap): unknown {
  return [reflectClone(fieldProps)];
}

function nameOf(fieldProps: EntityMap): string | undefined {
  return scalarString(prop(fieldProps, props.GROUP_NAME));
}

const iterCases: IterCase[] = [
  { testTitle: "for_each visits all 5 fields/groups incl. nested (go ForEach case)", op: { kind: "forEachCount", expected: 5 } },
  { testTitle: "for_each terminates when the callback says so", op: { kind: "forEachTerminateAfter", n: 2, expected: 2 } },
  { testTitle: "for_each with skip_fields on groups does not descend", op: { kind: "forEachSkipGroups", expected: 3 } },
  {
    testTitle: "for_each visits in read order, depth-first",
    op: { kind: "forEachNames", expected: ["Primary ID", "User Name", "Address Details", "City Name", "Postal Code"] },
  },
  { testTitle: "filter keep everything leaves the model unchanged (go Filter case 1)", op: { kind: "filter", remove: "none", expected: userInformationModel } },
  { testTitle: "filter removes fields whose name ends with 'Name' (go Filter case 2)", op: { kind: "filter", remove: "nameSuffix", expected: filteredNoNameSuffix } },
  { testTitle: "filter removes groups, keeping plain fields (go Filter case 3)", op: { kind: "filter", remove: "groups", expected: filteredNoGroups } },
  { testTitle: "map identity leaves the model unchanged (go Map case 1)", op: { kind: "map", rename: "none", expected: userInformationModel } },
  { testTitle: "map appends ' Found' to names ending with 'Name' (go Map case 2)", op: { kind: "map", rename: "nameSuffixFound", expected: mappedNameSuffixFound } },
  { testTitle: "map appends ' Found' to group names (go Map case 3)", op: { kind: "map", rename: "groupNameFound", expected: mappedGroupNameFound } },
];

test("iter_cases: iter for_each/filter/map walks (src/iter/application.ts)", () => {
  const report = new TestReport("iter_cases", "iter for_each/filter/map walks (src/iter/application.ts)");
  for (const testCase of iterCases) {
    report.beginCase(newTestTitle(testCase.testTitle));
    const op = testCase.op;
    try {
      if (op.kind === "forEachCount") {
        let count = 0;
        forEach(stamped(userInformationModel()), () => {
          count += 1;
          return Visit.CONTINUE;
        });
        if (count !== op.expected) {
          report.failCase(`count: expected ${op.expected}, got ${count}`);
        }
      } else if (op.kind === "forEachTerminateAfter") {
        let count = 0;
        const n = op.n;
        forEach(stamped(userInformationModel()), () => {
          count += 1;
          return count >= n ? Visit.TERMINATE : Visit.CONTINUE;
        });
        if (count !== op.expected) {
          report.failCase(`count: expected ${op.expected}, got ${count}`);
        }
      } else if (op.kind === "forEachSkipGroups") {
        let count = 0;
        forEach(stamped(userInformationModel()), (fieldProps) => {
          count += 1;
          return new Visit(false, isGroup(fieldProps));
        });
        if (count !== op.expected) {
          report.failCase(`count: expected ${op.expected}, got ${count}`);
        }
      } else if (op.kind === "forEachNames") {
        const names: string[] = [];
        forEach(stamped(userInformationModel()), (fieldProps) => {
          names.push(nameOf(fieldProps) ?? "<missing>");
          return Visit.CONTINUE;
        });
        if (JSON.stringify(names) !== JSON.stringify(op.expected)) {
          report.failCase(`names: expected ${JSON.stringify(op.expected)}, got ${JSON.stringify(names)}`);
        }
      } else if (op.kind === "filter") {
        const model = stamped(userInformationModel());
        const remove = op.remove;
        filter(model, (fieldProps) => {
          let retain = true;
          if (remove === "nameSuffix") {
            const name = nameOf(fieldProps);
            retain = name === undefined || !name.endsWith("Name");
          } else if (remove === "groups") {
            retain = !isGroup(fieldProps);
          }
          return new FilterDecision(retain, false);
        });
        const expected = stamped(op.expected());
        if (!areEqual(model, expected)) {
          report.failCase(`model: expected ${JSON.stringify(expected)}, got ${JSON.stringify(model)}`);
        }
      } else {
        const model = stamped(userInformationModel());
        const rename = op.rename;
        map(model, (fieldProps) => {
          let entry: unknown;
          if (rename === "nameSuffixFound") {
            const name = nameOf(fieldProps);
            entry = name !== undefined && name.endsWith("Name") ? renamedEntry(fieldProps, " Found") : propsEntry(fieldProps);
          } else if (rename === "groupNameFound") {
            entry = isGroup(fieldProps) ? renamedEntry(fieldProps, " Found") : propsEntry(fieldProps);
          } else {
            entry = propsEntry(fieldProps);
          }
          return [entry, false];
        });
        const expected = stamped(op.expected());
        if (!areEqual(model, expected)) {
          report.failCase(`model: expected ${JSON.stringify(expected)}, got ${JSON.stringify(model)}`);
        }
      }
    } catch (err) {
      report.failCase(`unexpected error: ${String(err)}`);
    }
  }
  report.finish();
});
