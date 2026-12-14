// Data-driven suites for the metadatamodel `fieldcolumns` subdomain
// (ADR 0004/0009): src/fieldcolumns/{domain,application}.ts — extraction
// of model fields as flat 2D columns, skip, and reposition. Mirrors
// libs/rust/metadatamodel/tests/fieldcolumns/main.rs: the case tables are
// adapted to TS values (plain object literals instead of entity_map!).

import { test } from "vitest";
import { TestReport, newTestTitle } from "@dyn-rt/test-support";
import { scalarString } from "@dyn-rt/reflect";
import { FIELDS_KEY, assignDepths, fieldsOf, prop, propsOf, setProp, props } from "../src/core/index.ts";
import type { EntityMap, MetadataModel } from "../src/core/index.ts";
import { ColumnFields, PropMatch, extract, skip } from "../src/fieldcolumns/index.ts";
import type { ExtractOptions } from "../src/fieldcolumns/index.ts";

/// Stamps the mandatory `group:depth` record (enforced at subdomain entry points).
function stamped(model: MetadataModel): MetadataModel {
  assignDepths(model);
  return model;
}

// ---------------------------------------------------------------------------
// sample model
// ---------------------------------------------------------------------------

/** The props map of a plain field. */
function fieldProps(pathKey: string, name: string, dataType: string): EntityMap {
  return {
    [props.GROUP_PATH_KEY]: pathKey,
    [props.GROUP_NAME]: name,
    [props.FIELD_DATA_TYPE]: dataType,
  };
}

/** A field entry: an array whose first element is the props map. */
function field(pathKey: string, name: string, dataType: string): EntityMap[] {
  return [fieldProps(pathKey, name, dataType)];
}

/**
 * Root group with read order [SourceId, Bio, Skills, Site, Geo]:
 * - SourceId: plain field
 * - Bio: plain field with view:column_position before SourceId
 * - Skills: field with 2 separate columns (header format "skill [*]")
 * - Site: nested group with fields Country, City
 * - Geo: non-nested group expanded into 2 separate columns (Lat, Lng)
 */
function sampleModel(): MetadataModel {
  const sourceId = field("$['group:fields'][*]['SourceId'][*]", "source id", "Number");

  const bioProps = fieldProps("$['group:fields'][*]['Bio'][*]", "bio", "Boolean");
  bioProps[props.VIEW_COLUMN_POSITION] = {
    [props.GROUP_PATH_KEY]: "$['group:fields'][*]['SourceId'][*]",
    [props.VIEW_POSITION_BEFORE]: true,
  };
  const bio = [bioProps];

  const skillsProps = fieldProps("$['group:fields'][*]['Skills'][*]", "skill", "Text");
  skillsProps[props.VIEW_VALUES_IN_SEPARATE_COLUMNS] = true;
  skillsProps[props.VIEW_MAX_VALUES_IN_SEPARATE_COLUMNS] = 2;
  skillsProps[props.VIEW_SEPARATE_COLUMNS_HEADER_FORMAT] = "skill [*]";
  const skills = [skillsProps];

  const site = [
    {
      [props.GROUP_PATH_KEY]: "$['group:fields'][*]['Site'][*]",
      [props.GROUP_NAME]: "site",
      [FIELDS_KEY]: [
        {
          Country: field("$['group:fields'][*]['Site'][*]['group:fields'][*]['Country'][*]", "country", "Text"),
          City: field("$['group:fields'][*]['Site'][*]['group:fields'][*]['City'][*]", "city", "Text"),
        },
      ],
    },
  ];

  const geoInner: EntityMap = {
    [props.GROUP_PATH_KEY]: "$['group:fields'][*]['Geo'][*]",
    [props.GROUP_NAME]: "geo",
    [props.VIEW_VALUES_IN_SEPARATE_COLUMNS]: true,
    [props.VIEW_MAX_VALUES_IN_SEPARATE_COLUMNS]: 2,
    [FIELDS_KEY]: [
      {
        Lat: field("$['group:fields'][*]['Geo'][*]['group:fields'][*]['Lat'][*]", "lat", "Number"),
        Lng: field("$['group:fields'][*]['Geo'][*]['group:fields'][*]['Lng'][*]", "lng", "Number"),
      },
    ],
  };
  const geo = [geoInner];

  return {
    [props.GROUP_PATH_KEY]: "$",
    [props.GROUP_NAME]: "root",
    [props.GROUP_READ_ORDER_OF_FIELDS]: ["SourceId", "Bio", "Skills", "Site", "Geo"],
    [FIELDS_KEY]: [
      {
        SourceId: sourceId,
        Bio: bio,
        Skills: skills,
        Site: site,
        Geo: geo,
      },
    ],
  };
}

// ---------------------------------------------------------------------------
// cases
// ---------------------------------------------------------------------------

type FieldColumnsOp =
  { kind: "extract"; expectedKeys: string[]; expectedNames: string[] } | { kind: "extractSkip"; skipMatch: PropMatch; expectedKeys: string[] } | { kind: "extractReposition"; expectedKeys: string[] };

interface FieldColumnsCase {
  testTitle?: string;
  op: FieldColumnsOp;
}

/** The unskipped column keys (RowKeys) in read order. */
function columnKeys(fields: ColumnFields): string[] {
  return fields.columns().map((p) => p.columnKey());
}

function columnNames(fields: ColumnFields): string[] {
  return fields.columns().map((p) => scalarString(fields.getByKey(p.rowKey)?.props[props.GROUP_NAME]) ?? "<missing>");
}

const ALL_KEYS = ["'1.SourceId'", "'1.Bio'", "'1.Skills'@0", "'1.Skills'@1", "'2.Country'", "'2.City'", "'2.Lat'='1.Geo'@0", "'2.Lng'='1.Geo'@0", "'2.Lat'='1.Geo'@1", "'2.Lng'='1.Geo'@1"];

const fieldcolumnsCases: FieldColumnsCase[] = [
  {
    testTitle: "extract: plain fields, separate-column field, nested group, group-as-columns",
    op: {
      kind: "extract",
      expectedKeys: ALL_KEYS,
      expectedNames: ["source id", "bio", "skill 1", "skill 2", "country", "city", "lat 1", "lng 1", "lat 2", "lng 2"],
    },
  },
  {
    testTitle: "skip removes matching columns from the current read order",
    op: {
      kind: "extractSkip",
      skipMatch: new PropMatch([[props.GROUP_NAME, "bio"]]),
      expectedKeys: ["'1.SourceId'", "'1.Skills'@0", "'1.Skills'@1", "'2.Country'", "'2.City'", "'2.Lat'='1.Geo'@0", "'2.Lng'='1.Geo'@0", "'2.Lat'='1.Geo'@1", "'2.Lng'='1.Geo'@1"],
    },
  },
  {
    testTitle: "view:column_position with position_before moves bio before source id",
    op: {
      kind: "extractReposition",
      expectedKeys: ["'1.Bio'", "'1.SourceId'", "'1.Skills'@0", "'1.Skills'@1", "'2.Country'", "'2.City'", "'2.Lat'='1.Geo'@0", "'2.Lng'='1.Geo'@0", "'2.Lat'='1.Geo'@1", "'2.Lng'='1.Geo'@1"],
    },
  },
];

test("fieldcolumns_cases: fieldcolumns extraction / skip / reposition (src/fieldcolumns)", () => {
  const report = new TestReport("fieldcolumns_cases", "fieldcolumns extraction / skip / reposition (src/fieldcolumns)");
  for (const testCase of fieldcolumnsCases) {
    report.beginCase(newTestTitle(testCase.testTitle));
    try {
      const model = stamped(sampleModel());
      const options: ExtractOptions = {};
      const fields = extract(model, options);
      const op = testCase.op;
      if (op.kind === "extract") {
        const keys = columnKeys(fields);
        if (JSON.stringify(keys) !== JSON.stringify(op.expectedKeys)) {
          report.failCase(`keys: expected ${JSON.stringify(op.expectedKeys)}, got ${JSON.stringify(keys)}`);
        }
        const names = columnNames(fields);
        if (JSON.stringify(names) !== JSON.stringify(op.expectedNames)) {
          report.failCase(`names: expected ${JSON.stringify(op.expectedNames)}, got ${JSON.stringify(names)}`);
        }
      } else if (op.kind === "extractSkip") {
        skip(fields, op.skipMatch, undefined);
        const keys = columnKeys(fields);
        if (JSON.stringify(keys) !== JSON.stringify(op.expectedKeys)) {
          report.failCase(`keys: expected ${JSON.stringify(op.expectedKeys)}, got ${JSON.stringify(keys)}`);
        }
      } else {
        fields.reposition();
        const keys = columnKeys(fields);
        if (JSON.stringify(keys) !== JSON.stringify(op.expectedKeys)) {
          report.failCase(`keys: expected ${JSON.stringify(op.expectedKeys)}, got ${JSON.stringify(keys)}`);
        }
      }
    } catch (err) {
      report.failCase(`unexpected error: ${String(err)}`);
    }
  }
  report.finish();
});

/**
 * The mandatory `group:depth` record is enforced at entry points: `extract`
 * rejects a model without it (or with a wrong depth), and short data-path
 * forms are not valid stored `group:path_key` templates.
 */
interface GateCase {
  testTitle?: string;
  run: () => string;
  expectError: string;
}

const gateCases: GateCase[] = [
  {
    testTitle: "unstamped model is rejected (missing mandatory group:depth)",
    run: () => {
      extract(sampleModel(), {});
      return "ok";
    },
    expectError: "missing mandatory",
  },
  {
    testTitle: "wrong root group:depth is rejected",
    run: () => {
      const model = stamped(sampleModel());
      setProp(model, props.GROUP_DEPTH, 7);
      extract(model, {});
      return "ok";
    },
    expectError: "expected 0",
  },
  {
    testTitle: "a short data-path form is not a valid stored group:path_key template",
    run: () => {
      const model = stamped(sampleModel());
      const sourceIdEntry = prop(fieldsOf(model), "SourceId");
      if (sourceIdEntry === undefined) throw new Error("no SourceId");
      setProp(propsOf(sourceIdEntry), props.GROUP_PATH_KEY, "$.SourceId[*]");
      extract(model, {});
      return "ok";
    },
    expectError: "not the canonical structural template",
  },
];

test("extract_enforces_group_depth: entry-point gate of the mandatory group:depth record", () => {
  const report = new TestReport("extract_enforces_group_depth", "Entry-point enforcement of the mandatory group:depth record (src/fieldcolumns extract).");
  for (const testCase of gateCases) {
    report.beginCase(newTestTitle(testCase.testTitle));
    let error: string | undefined;
    try {
      const result = testCase.run();
      if (result !== "ok") report.failCase(`expected error containing ${JSON.stringify(testCase.expectError)}, got ${JSON.stringify(result)}`);
    } catch (err) {
      error = String(err);
    }
    if (error !== undefined && !error.includes(testCase.expectError)) {
      report.failCase(`expected error containing ${JSON.stringify(testCase.expectError)}, got ${error}`);
    } else if (error === undefined) {
      report.failCase(`expected error containing ${JSON.stringify(testCase.expectError)}, got Ok`);
    }
  }
  report.finish();
});
