// Data-driven suites for the metadatamodel `core` subdomain (ADR 0004/0009):
// src/core/domain.ts + src/core/application.ts — property getters, the
// templated `group:path_key` post-processing (schema path vs data path),
// and the strict cardinality rule. Mirrors
// libs/rust/metadatamodel/tests/core/main.rs: the case tables are adapted to
// TS values (plain object literals instead of entity_map!/structs).

import { test } from "vitest";
import { TestReport, newTestTitle } from "@dyn-rt/test-support";
import { scalarString } from "@dyn-rt/reflect";
import {
  Cardinality,
  FIELDS_KEY,
  assignDepths,
  cardinalityOf,
  checkValueCardinality,
  dataPath,
  dataPathModelAware,
  depthOf,
  fieldsOf,
  nameOf,
  pathKeyOf,
  prop,
  propsOf,
  props,
  schemaPath,
  setProp,
  validateModel,
} from "../src/core/index.ts";
import type { MetadataModel } from "../src/core/index.ts";

// ---------------------------------------------------------------------------
// template path cases
// ---------------------------------------------------------------------------

type TemplateOp = { kind: "schemaPath"; indices: number[] } | { kind: "dataPath"; indices: number[]; cardinality: Cardinality };

interface TemplateCase {
  testTitle?: string;
  template: string;
  op: TemplateOp;
  expected?: string;
  expectError?: string;
}

const templateCases: TemplateCase[] = [
  // schema path: every [*] replaced by an index, nothing trimmed
  {
    testTitle: "schema path of a field substitutes all wildcards",
    template: "$['group:fields'][*]['Bio'][*]",
    op: { kind: "schemaPath", indices: [0, 0] },
    expected: "$['group:fields'][0].Bio[0]",
  },
  {
    testTitle: "schema path of a nested group field",
    template: "$['group:fields'][*]['Site'][*]['group:fields'][*]['Country'][*]",
    op: { kind: "schemaPath", indices: [0, 1, 0, 2] },
    expected: "$['group:fields'][0].Site[1]['group:fields'][0].Country[2]",
  },
  // data path, array cardinality: group:fields + its [*] trimmed,
  // remaining [*] indexed
  {
    testTitle: "data path of an array field trims group:fields and indexes the value",
    template: "$['group:fields'][*]['Bio'][*]",
    op: { kind: "dataPath", indices: [2], cardinality: Cardinality.Array },
    expected: "$.Bio[2]",
  },
  // data path, single cardinality: trailing [*] trimmed, no index
  {
    testTitle: "data path of a single field trims the trailing [*]",
    template: "$['group:fields'][*]['Bio'][*]",
    op: { kind: "dataPath", indices: [], cardinality: Cardinality.Single },
    expected: "$.Bio",
  },
  {
    testTitle: "data path of a nested array field keeps group entry and value indices",
    template: "$['group:fields'][*]['Site'][*]['group:fields'][*]['Country'][*]",
    op: { kind: "dataPath", indices: [1, 2], cardinality: Cardinality.Array },
    expected: "$.Site[1].Country[2]",
  },
  {
    testTitle: "root template data path is the root",
    template: "$",
    op: { kind: "dataPath", indices: [], cardinality: Cardinality.Array },
    expected: "$",
  },
  // go behavior: missing indices default to 0
  {
    testTitle: "schema path defaults missing indices to 0",
    template: "$['group:fields'][*]['Bio'][*]",
    op: { kind: "schemaPath", indices: [0] },
    expected: "$['group:fields'][0].Bio[0]",
  },
  {
    testTitle: "data path defaults a missing trailing index to 0",
    template: "$['group:fields'][*]['Site'][*]['group:fields'][*]['Country'][*]",
    op: { kind: "dataPath", indices: [1], cardinality: Cardinality.Array },
    expected: "$.Site[1].Country[0]",
  },
];

test("template_cases: group:path_key template post-processing (schemaPath / dataPath)", () => {
  const report = new TestReport("template_cases", "group:path_key template post-processing: schemaPath / dataPath (src/core/application.ts)");
  for (const testCase of templateCases) {
    report.beginCase(newTestTitle(testCase.testTitle));
    let result: string | undefined;
    let error: string | undefined;
    try {
      result = testCase.op.kind === "schemaPath" ? schemaPath(testCase.template, testCase.op.indices) : dataPath(testCase.template, testCase.op.indices, testCase.op.cardinality);
    } catch (err) {
      error = String(err);
    }
    if (testCase.expectError !== undefined) {
      if (error === undefined) {
        report.failCase(`expected error containing ${JSON.stringify(testCase.expectError)}, got ${JSON.stringify(result)}`);
      } else if (!error.includes(testCase.expectError)) {
        report.failCase(`expected error containing ${JSON.stringify(testCase.expectError)}, got ${error}`);
      }
    } else if (error !== undefined) {
      report.failCase(`unexpected error: ${error}`);
    } else if (result !== testCase.expected) {
      report.failCase(`template ${testCase.template}: expected ${JSON.stringify(testCase.expected)}, got ${JSON.stringify(result)}`);
    }
  }
  report.finish();
});

// ---------------------------------------------------------------------------
// model property cases
// ---------------------------------------------------------------------------

/** A small metadata model: root group with fields SourceId (single) and
 * Bio (array, default), and a nested group Site with field Country. */
function sampleModel(): MetadataModel {
  return {
    [props.GROUP_PATH_KEY]: "$",
    [props.GROUP_NAME]: "Vector Data",
    [FIELDS_KEY]: [
      {
        SourceId: [
          {
            [props.GROUP_PATH_KEY]: "$['group:fields'][*]['SourceId'][*]",
            [props.GROUP_NAME]: "source id",
            [props.FIELD_DATA_TYPE]: "Number",
            [props.FIELD_CARDINALITY]: "single",
          },
        ],
        Bio: [
          {
            [props.GROUP_PATH_KEY]: "$['group:fields'][*]['Bio'][*]",
            [props.FIELD_DATA_TYPE]: "Boolean",
          },
        ],
        Site: [
          {
            [props.GROUP_PATH_KEY]: "$['group:fields'][*]['Site'][*]",
            [props.GROUP_CARDINALITY]: "array",
            [FIELDS_KEY]: [
              {
                Country: [
                  {
                    [props.GROUP_PATH_KEY]: "$['group:fields'][*]['Site'][*]['group:fields'][*]['Country'][*]",
                    [props.FIELD_DATA_TYPE]: "Text",
                  },
                ],
              },
            ],
          },
        ],
      },
    ],
  };
}

type ModelOp =
  | { kind: "pathKeyOf"; expected: string }
  | { kind: "nameOf"; defaultName: string; expected: string }
  | { kind: "fieldsContain"; field: string }
  | { kind: "propsDataType"; field: string; expected: string }
  | { kind: "cardinalityOf"; field: string; expected: Cardinality }
  | { kind: "checkCardinality"; value: unknown; cardinality: Cardinality; expectError?: string };

interface ModelCase {
  testTitle?: string;
  op: ModelOp;
}

const modelCases: ModelCase[] = [
  { testTitle: "root group path key", op: { kind: "pathKeyOf", expected: "$" } },
  { testTitle: "name from group:name", op: { kind: "nameOf", defaultName: "", expected: "Vector Data" } },
  { testTitle: "fields_of exposes the nested group", op: { kind: "fieldsContain", field: "Site" } },
  { testTitle: "props_of unwraps the field props array", op: { kind: "propsDataType", field: "SourceId", expected: "Number" } },
  { testTitle: "explicit single cardinality", op: { kind: "cardinalityOf", field: "SourceId", expected: Cardinality.Single } },
  { testTitle: "cardinality defaults to array", op: { kind: "cardinalityOf", field: "Bio", expected: Cardinality.Array } },
  { testTitle: "array value satisfies array cardinality", op: { kind: "checkCardinality", value: [1], cardinality: Cardinality.Array } },
  {
    testTitle: "single value violates array cardinality (strict)",
    op: { kind: "checkCardinality", value: 1, cardinality: Cardinality.Array, expectError: "cardinality violation" },
  },
  {
    testTitle: "array value violates single cardinality (strict)",
    op: { kind: "checkCardinality", value: [1], cardinality: Cardinality.Single, expectError: "cardinality violation" },
  },
  { testTitle: "single value satisfies single cardinality", op: { kind: "checkCardinality", value: "text", cardinality: Cardinality.Single } },
];

test("model_cases: model property getters + strict cardinality", () => {
  const report = new TestReport("model_cases", "model property getters + strict cardinality (src/core/application.ts)");
  for (const testCase of modelCases) {
    report.beginCase(newTestTitle(testCase.testTitle));
    const model = sampleModel();
    const op = testCase.op;
    try {
      switch (op.kind) {
        case "pathKeyOf": {
          const got = pathKeyOf(model);
          if (got !== op.expected) report.failCase(`expected ${JSON.stringify(op.expected)}, got ${JSON.stringify(got)}`);
          break;
        }
        case "nameOf": {
          const got = nameOf(model, op.defaultName);
          if (got !== op.expected) report.failCase(`expected ${JSON.stringify(op.expected)}, got ${JSON.stringify(got)}`);
          break;
        }
        case "fieldsContain": {
          const fields = fieldsOf(model);
          if (prop(fields, op.field) === undefined) {
            report.failCase(`fields object has no ${JSON.stringify(op.field)} entry`);
          }
          break;
        }
        case "propsDataType": {
          const fields = fieldsOf(model);
          const entry = prop(fields, op.field);
          if (entry === undefined) {
            report.failCase(`no field entry ${JSON.stringify(op.field)}`);
            break;
          }
          const fieldProps = propsOf(entry);
          const got = scalarString(prop(fieldProps, props.FIELD_DATA_TYPE));
          if (got !== op.expected) report.failCase(`expected ${JSON.stringify(op.expected)}, got ${JSON.stringify(got)}`);
          break;
        }
        case "cardinalityOf": {
          const fields = fieldsOf(model);
          const entry = prop(fields, op.field);
          if (entry === undefined) {
            report.failCase(`no field entry ${JSON.stringify(op.field)}`);
            break;
          }
          const got = cardinalityOf(propsOf(entry));
          if (got !== op.expected) report.failCase(`expected ${JSON.stringify(op.expected)}, got ${JSON.stringify(got)}`);
          break;
        }
        case "checkCardinality": {
          let error: string | undefined;
          try {
            checkValueCardinality(op.value, op.cardinality);
          } catch (err) {
            error = String(err);
          }
          if (op.expectError !== undefined) {
            if (error === undefined) {
              report.failCase(`expected error containing ${JSON.stringify(op.expectError)}, got Ok`);
            } else if (!error.includes(op.expectError)) {
              report.failCase(`expected error containing ${JSON.stringify(op.expectError)}, got ${error}`);
            }
          } else if (error !== undefined) {
            report.failCase(`unexpected error: ${error}`);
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

// ---------------------------------------------------------------------------
// group:depth cases (mandatory tree-depth record, root = 0)
// ---------------------------------------------------------------------------

/** A nested model: root with a leaf field `Name` and a nested group
 * `Details` containing `Bio`. */
function depthModel(): MetadataModel {
  return {
    [props.GROUP_PATH_KEY]: "$",
    [FIELDS_KEY]: [
      {
        Name: [
          {
            [props.GROUP_PATH_KEY]: "$['group:fields'][*]['Name'][*]",
          },
        ],
        Details: [
          {
            [props.GROUP_PATH_KEY]: "$['group:fields'][*]['Details'][*]",
            [FIELDS_KEY]: [
              {
                Bio: [
                  {
                    [props.GROUP_PATH_KEY]: "$['group:fields'][*]['Details'][*]['group:fields'][*]['Bio'][*]",
                  },
                ],
              },
            ],
          },
        ],
      },
    ],
  };
}

function collectDepths(group: MetadataModel, path: string, out: Array<[string, number]>): void {
  let depth = -1;
  try {
    depth = depthOf(group);
  } catch {
    depth = -1;
  }
  out.push([path, depth]);
  let fields: Record<string, unknown> | undefined;
  try {
    fields = fieldsOf(group);
  } catch {
    fields = undefined;
  }
  if (fields !== undefined) {
    for (const key of Object.keys(fields)) {
      try {
        collectDepths(propsOf(fields[key]), `${path}.${key}`, out);
      } catch {
        // skip unreadable entries (mirrors the Rust `if let Ok(...)` guards)
      }
    }
  }
}

function renderDepths(model: MetadataModel): string {
  const out: Array<[string, number]> = [];
  collectDepths(model, "$", out);
  return out.map(([path, depth]) => `${path}=${depth}`).join(",");
}

type Outcome = { ok: string } | { err: string };

function runOutcome(fn: () => string): Outcome {
  try {
    return { ok: fn() };
  } catch (err) {
    return { err: err instanceof Error ? err.message : String(err) };
  }
}

interface OutcomeCase {
  testTitle?: string;
  run: () => Outcome;
  expected: Outcome;
}

const depthCases: OutcomeCase[] = [
  {
    testTitle: "assign_depths stamps group:depth on every group/field, root = 0",
    run: () =>
      runOutcome(() => {
        const model = depthModel();
        assignDepths(model);
        return renderDepths(model);
      }),
    expected: { ok: "$=0,$.Name=1,$.Details=1,$.Details.Bio=2" },
  },
  {
    testTitle: "depth_of reads the stamped root depth",
    run: () =>
      runOutcome(() => {
        const model = depthModel();
        assignDepths(model);
        return String(depthOf(model));
      }),
    expected: { ok: "0" },
  },
  {
    testTitle: "depth_of is mandatory: a missing group:depth is an error",
    run: () => runOutcome(() => String(depthOf(depthModel()))),
    expected: { err: "missing property" },
  },
  {
    testTitle: "assign_depths overwrites stale depth values",
    run: () =>
      runOutcome(() => {
        const model = depthModel();
        setProp(model, props.GROUP_DEPTH, 99);
        assignDepths(model);
        return renderDepths(model);
      }),
    expected: { ok: "$=0,$.Name=1,$.Details=1,$.Details.Bio=2" },
  },
  {
    // TS adaptation: the TS error vocabulary renders "invalid model: ..."
    // where Rust's Display renders "invalid metadata model: ..."
    testTitle: "depth_of rejects a non-integer group:depth",
    run: () =>
      runOutcome(() => {
        const model = depthModel();
        setProp(model, props.GROUP_DEPTH, "deep");
        return String(depthOf(model));
      }),
    expected: { err: "invalid model" },
  },
];

test("depth_cases: the mandatory group:depth tree-depth record (assignDepths / depthOf)", () => {
  const report = new TestReport("depth_cases", "Suite for src/core/application.ts: the mandatory group:depth tree-depth record (assignDepths/depthOf).");
  for (const testCase of depthCases) {
    const title = newTestTitle(testCase.testTitle);
    report.beginCase(title);
    const got = testCase.run();
    if ("ok" in testCase.expected && "ok" in got) {
      if (got.ok !== testCase.expected.ok) {
        report.failCase(`expected ${JSON.stringify(testCase.expected.ok)}, got ${JSON.stringify(got.ok)}`);
      }
    } else if ("err" in testCase.expected && "err" in got) {
      if (!got.err.includes(testCase.expected.err)) {
        report.failCase(`expected error containing ${JSON.stringify(testCase.expected.err)}, got ${got.err}`);
      }
    } else {
      report.failCase(`expected ${JSON.stringify(testCase.expected)}, got ${JSON.stringify(got)}`);
    }
  }
  report.finish();
});

// ---------------------------------------------------------------------------
// canonical template -> schema path vs data path (model-aware)
// ---------------------------------------------------------------------------

/** Root with a single-cardinality group `Profile` holding a field `Age` —
 * all path keys canonical (trailing [*] kept even for single). */
function singleNestedModel(ageCardinality: string): MetadataModel {
  const model: MetadataModel = {
    [props.GROUP_PATH_KEY]: "$",
    [FIELDS_KEY]: [
      {
        Profile: [
          {
            [props.GROUP_PATH_KEY]: "$['group:fields'][*]['Profile'][*]",
            [props.GROUP_CARDINALITY]: "single",
            [FIELDS_KEY]: [
              {
                Age: [
                  {
                    [props.GROUP_PATH_KEY]: "$['group:fields'][*]['Profile'][*]['group:fields'][*]['Age'][*]",
                    [props.FIELD_CARDINALITY]: ageCardinality,
                  },
                ],
              },
            ],
          },
        ],
      },
    ],
  };
  assignDepths(model);
  return model;
}

const AGE_TEMPLATE = "$['group:fields'][*]['Profile'][*]['group:fields'][*]['Age'][*]";

interface PathCase {
  testTitle?: string;
  run: () => string;
  expected: string;
}

const pathCases: PathCase[] = [
  {
    testTitle: "schema_path substitutes every [*] — the path to the field's props in the model itself",
    run: () => schemaPath(AGE_TEMPLATE, [3]),
    expected: "$['group:fields'][3].Profile[0]['group:fields'][0].Age[0]",
  },
  {
    testTitle: "model-aware data path: single nodes' [*] become plain member access (.)",
    run: () => dataPathModelAware(AGE_TEMPLATE, singleNestedModel("single"), [], false),
    expected: "$.Profile.Age",
  },
  {
    testTitle: "model-aware data path: array leaf's [*] is indexed, single group's [*] dropped",
    run: () => dataPathModelAware(AGE_TEMPLATE, singleNestedModel("array"), [4], true),
    expected: "$.Profile.Age[4]",
  },
  {
    testTitle: "index_last_wildcard=false reads the whole leaf value (flattener/unflattener cell reads)",
    run: () => dataPathModelAware(AGE_TEMPLATE, singleNestedModel("array"), [4], false),
    expected: "$.Profile.Age",
  },
];

test("canonical_template_schema_vs_data_paths: schemaPath vs dataPathModelAware", () => {
  const report = new TestReport(
    "canonical_template_schema_vs_data_paths",
    "Suite for src/core/application.ts: canonical group:path_key templates — schemaPath (model props) vs dataPathModelAware (data).",
  );
  for (const testCase of pathCases) {
    const title = newTestTitle(testCase.testTitle);
    report.beginCase(title);
    try {
      const got = testCase.run();
      if (got !== testCase.expected) {
        report.failCase(`expected ${JSON.stringify(testCase.expected)}, got ${JSON.stringify(got)}`);
      }
    } catch (err) {
      report.failCase(`unexpected error: ${String(err)}`);
    }
  }
  report.finish();
});

// ---------------------------------------------------------------------------
// validate_model: canonical bracket-form path keys + mandatory depth
// ---------------------------------------------------------------------------

/** A model whose field key has a space — valid because the canonical
 * template uses the bracket form: `$['group:fields'][*]['First Name'][*]`. */
function oddKeyModel(dotForm: boolean): MetadataModel {
  const keyTemplate = dotForm ? "$['group:fields'][*].First Name[*]" : "$['group:fields'][*]['First Name'][*]";
  const model: MetadataModel = {
    [props.GROUP_PATH_KEY]: "$",
    [FIELDS_KEY]: [
      {
        "First Name": [
          {
            [props.GROUP_PATH_KEY]: keyTemplate,
          },
        ],
      },
    ],
  };
  assignDepths(model);
  return model;
}

const validateCases: OutcomeCase[] = [
  {
    testTitle: "bracket-form name segments allow keys of any shape (e.g. 'First Name')",
    run: () => runOutcome(() => (validateModel(oddKeyModel(false)), "ok")),
    expected: { ok: "ok" },
  },
  {
    testTitle: "dot-form name segments are rejected (not canonical)",
    run: () => runOutcome(() => (validateModel(oddKeyModel(true)), "ok")),
    expected: { err: "not the canonical structural template" },
  },
  {
    testTitle: "missing group:depth is rejected at the gate",
    run: () =>
      runOutcome(() => {
        const model = oddKeyModel(false);
        delete model[props.GROUP_DEPTH];
        validateModel(model);
        return "ok";
      }),
    expected: { err: "missing mandatory" },
  },
];

test("validate_model_cases: canonical bracket-form group:path_key + mandatory group:depth", () => {
  const report = new TestReport("validate_model_cases", "Suite for src/core/application.ts validateModel: canonical bracket-form group:path_key + mandatory group:depth.");
  for (const testCase of validateCases) {
    const title = newTestTitle(testCase.testTitle);
    report.beginCase(title);
    const got = testCase.run();
    if ("ok" in testCase.expected && "ok" in got) {
      if (got.ok !== testCase.expected.ok) {
        report.failCase(`expected ${JSON.stringify(testCase.expected.ok)}, got ${JSON.stringify(got.ok)}`);
      }
    } else if ("err" in testCase.expected && "err" in got) {
      if (!got.err.includes(testCase.expected.err)) {
        report.failCase(`expected error containing ${JSON.stringify(testCase.expected.err)}, got ${got.err}`);
      }
    } else {
      report.failCase(`expected ${JSON.stringify(testCase.expected)}, got ${JSON.stringify(got)}`);
    }
  }
  report.finish();
});
