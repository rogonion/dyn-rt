// Data-driven suite for the metadatamodel `groupindex` subdomain's stable
// string rendering (ADR 0004/0009): src/groupindex/domain.ts —
// `renderStableString` over the reflect shapes and
// `Signature.generateSignature` over rows of cells. Mirrors
// libs/rust/metadatamodel/tests/groupindex/main.rs.
//
// TS adaptations of the Rust case table: Rust structs become user classes
// (reflect "Class" kind, rendered `Name#{field:value,...}` in own-key
// order), and the cases with no TS analogue are dropped — Box/Option/Rc/Arc/
// RefCell/Mutex indirections (JS has no pointer wrappers; `reflectRef` never
// yields Indirection) and Rust enums/tuples (no runtime analogue; TS enums
// compile to plain objects). The opaque-leaf case (Rust's `Native`, rendered
// as its type name) is covered with a function value, which `stableString`
// renders as its kind name.

import { test } from "vitest";
import { TestReport, newTestTitle } from "@dyn-rt/test-support";
import { GroupCollection, GroupIndexNode, Signature, renderStableString } from "../src/groupindex/index.ts";
import type { Row } from "../src/rows/index.ts";

/** Rust's `Point { x, y }` with `#[reflect(rename = "X"/"Y")]` becomes a
 * class with X/Y fields (own-key order is the declaration order). */
class Point {
  X: number;
  Y: number;
  constructor(x: number, y: number) {
    this.X = x;
    this.Y = y;
  }
}

interface RenderCase {
  testTitle?: string;
  value: unknown;
  expected: string;
}

const renderCases: RenderCase[] = [
  { testTitle: "number scalar renders bare", value: 42, expected: "42" },
  { testTitle: "float scalar renders via toString", value: 1.5, expected: "1.5" },
  { testTitle: "bool scalar", value: true, expected: "true" },
  { testTitle: "string renders as-is (unquoted)", value: "Alice", expected: "Alice" },
  { testTitle: "sequence renders [a|b]", value: [1, 2], expected: "[1|2]" },
  { testTitle: "class instance renders Name#{field:v,...} in declaration order", value: new Point(1, 2), expected: "Point#{X:1,Y:2}" },
  { testTitle: "map renders {k:v} in insertion order, recursing into values", value: { a: 1, b: 2 }, expected: "{a:1,b:2}" },
  { testTitle: "single-entry map renders {k:v}", value: { k: 9 }, expected: "{k:9}" },
  { testTitle: "entity map renders as a map in insertion order", value: { a: 1, b: "x" }, expected: "{a:1,b:x}" },
  { testTitle: "JSON object/array render structurally", value: { a: 1, b: [true, "x"] }, expected: "{a:1,b:[true|x]}" },
  { testTitle: "null renders as null", value: null, expected: "null" },
  { testTitle: "JSON number renders via the scalar form", value: 2.5, expected: "2.5" },
  { testTitle: "sequence of class instances recurses through each instance", value: [new Point(1, 2), new Point(3, 4)], expected: "[Point#{X:1,Y:2}|Point#{X:3,Y:4}]" },
  { testTitle: "map values recurse through the value's own rendering", value: { p: new Point(1, 2) }, expected: "{p:Point#{X:1,Y:2}}" },
  { testTitle: "opaque leaf (function) renders as its type name (Rust's Native case)", value: () => 0, expected: "function" },
];

test("render_stable_string_cases: stable rendering over the reflect shapes", () => {
  const report = new TestReport("render_stable_string_cases", "groupindex renderStableString over the reflect shapes (src/groupindex/domain.ts)");
  for (const testCase of renderCases) {
    const title = newTestTitle(testCase.testTitle);
    report.beginCase(title);
    const got = renderStableString(testCase.value);
    if (got !== testCase.expected) {
      report.failCase(`expected ${JSON.stringify(testCase.expected)}, got ${JSON.stringify(got)}`);
    }
  }
  report.finish();
});

// ---------------------------------------------------------------------------
// Signature::generate_signature over row maps, cells read by key
// ---------------------------------------------------------------------------

interface SignatureCase {
  testTitle?: string;
  row: Row;
  columns: string[];
  expected: string;
}

const signatureCases: SignatureCase[] = [
  {
    testTitle: "signature reads the selected column by key and joins with |",
    row: { "'1.ID'": 1, "'1.Name'": "Alice" },
    columns: ["'1.ID'"],
    expected: "1",
  },
  {
    testTitle: "class-instance and sequence cells render structurally in the signature",
    row: { "'1.P'": new Point(1, 2), "'1.S'": ["a", "b"] },
    columns: ["'1.P'", "'1.S'"],
    expected: "Point#{X:1,Y:2}|[a|b]",
  },
  {
    testTitle: "empty column selection yields an empty signature",
    row: { "'1.ID'": 9 },
    columns: [],
    expected: "",
  },
  {
    testTitle: "a column key absent from the row renders as nil",
    row: { "'1.ID'": 9 },
    columns: ["'2.Missing'"],
    expected: "nil",
  },
];

test("generate_signature_cases: Signature.generateSignature over row maps", () => {
  const report = new TestReport("generate_signature_cases", "Signature.generateSignature over row maps, cells read by key (src/groupindex/domain.ts)");
  for (const testCase of signatureCases) {
    const title = newTestTitle(testCase.testTitle);
    report.beginCase(title);
    const signature = Signature.default();
    const got = signature.generateSignature(testCase.row, testCase.columns);
    if (got !== testCase.expected) {
      report.failCase(`expected ${JSON.stringify(testCase.expected)}, got ${JSON.stringify(got)}`);
    }
  }
  report.finish();
});

// ---------------------------------------------------------------------------
// group index nodes / collections (go's GroupIndexNode / GroupCollection)
// ---------------------------------------------------------------------------

interface IndexCase {
  testTitle?: string;
  run: () => string;
  expected: string;
}

const indexCases: IndexCase[] = [
  {
    testTitle: "getOrCreateInstance assigns sequential indices and reuses by signature",
    run: () => {
      const collection = new GroupCollection();
      const [i1, node1] = collection.getOrCreateInstance("sig-a", "$.A");
      const [i2, node2] = collection.getOrCreateInstance("sig-b", "$.A");
      const [i1Again, node1Again] = collection.getOrCreateInstance("sig-a", "$.A");
      return [i1, i2, i1Again, node1Again === node1, node1.myIndex, node1.pathKey, node2.myIndex].join(",");
    },
    expected: "0,1,0,true,0,$.A,1",
  },
  {
    testTitle: "getOrCreateGroup retrieves or creates nested group collections by suffix",
    run: () => {
      const node = new GroupIndexNode("$.G", 0);
      const inner = node.getOrCreateGroup("Details");
      const [index] = inner.getOrCreateInstance("sig", "$.G.Details");
      const again = node.getOrCreateGroup("Details");
      const other = node.getOrCreateGroup("Other");
      return [index, again === inner, other === inner, node.groups.length, node.groups.map(([s]) => s).join("|")].join(",");
    },
    expected: "0,true,false,2,Details|Other",
  },
];

test("group_index_cases: GroupIndexNode / GroupCollection get-or-create behavior", () => {
  const report = new TestReport("group_index_cases", "GroupIndexNode/GroupCollection get-or-create (src/groupindex/domain.ts)");
  for (const testCase of indexCases) {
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
