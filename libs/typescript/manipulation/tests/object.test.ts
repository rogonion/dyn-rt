// Data-driven suite for the DynObject entrypoint + string-path adapters +
// forEach + areEqual (ADR 0004/0009): tests src/application/object.ts,
// src/adapters/str.ts, src/application/for_each.ts, src/application/are_equal.ts
// — mirrors tests/application/object.rs and tests/adapters of libs/rust/manipulation.

import { test } from "vitest";
import { TestReport, newTestTitle, fixtures } from "@dyn-rt/test-support";
import { DynObject, ManipulationError, areEqual, areEqualWith, forEachStr, getStr, setStr, deleteStr } from "../src/index.ts";

interface ObjectCase {
  testTitle?: string;
  run: () => unknown;
  expected: unknown;
}

const objectCases: ObjectCase[] = [
  {
    testTitle: "DynObject.get with a text path",
    run: () => DynObject.new({ a: [9] }).get("$.a[0]")[0],
    expected: 9,
  },
  {
    testTitle: "DynObject.set then get round-trips",
    run: () => {
      const doc = DynObject.new({ a: 1 });
      doc.set("$.b.c", 5);
      return doc.get("$.b.c")[0];
    },
    expected: 5,
  },
  {
    testTitle: "DynObject.delete removes the value",
    run: () => {
      const doc = DynObject.new({ a: 1, b: 2 });
      const count = doc.delete("$.a");
      return `${count}:${JSON.stringify(doc.source)}`;
    },
    expected: '1:{"b":2}',
  },
  {
    testTitle: "read-only DynObject rejects set",
    run: () => {
      try {
        DynObject.readOnly({ a: 1 }).set("$.a", 2);
        return "no-throw";
      } catch (err) {
        return err instanceof ManipulationError ? err.kind : String(err);
      }
    },
    expected: "ValueAtPathSegmentInvalid",
  },
  {
    testTitle: "DynObject.forEach stops early on false",
    run: () => {
      const seen: unknown[] = [];
      DynObject.new([1, 2, 3]).forEach("$[*]", (v) => {
        seen.push(v);
        return seen.length < 2;
      });
      return seen.join(",");
    },
    expected: "1,2",
  },
  {
    testTitle: "string-path adapters get/set/delete",
    run: () => {
      const doc: Record<string, unknown> = { a: 1 };
      setStr(doc, "$.b", 2);
      const got = getStr(doc, "$.b")[0];
      const count = deleteStr(doc, "$.a");
      return `${got}:${count}:${JSON.stringify(doc)}`;
    },
    expected: '2:1:{"b":2}',
  },
  {
    testTitle: "forEachStr visits all matches",
    run: () => {
      const seen: unknown[] = [];
      forEachStr({ x: { n: 1 }, y: { n: 2 } }, "$..n", (v) => {
        seen.push(v);
        return true;
      });
      return seen.join(",");
    },
    expected: "1,2",
  },
  {
    testTitle: "areEqual is structural; areEqualWith honors a custom checker",
    run: () => {
      class Money {
        cents = 0;
        label = "";
        constructor(cents = 0, label = "") {
          this.cents = cents;
          this.label = label;
        }
      }
      const a = new Money(100, "a");
      const b = new Money(100, "b");
      const byCents = new Map<new (...args: never[]) => unknown, (l: unknown, r: unknown) => boolean>([[Money, (l, r) => (l as Money).cents === (r as Money).cents]]);
      return [
        areEqual({ a: [1, 2] }, { a: [1, 2] }),
        areEqual(fixtures.sampleUser(), fixtures.sampleUser()),
        areEqual(a, b), // false: label differs
        areEqualWith(a, b, byCents), // true: custom checker by cents
      ].join(",");
    },
    expected: "true,true,false,true",
  },
];

test("object/adapter cases (src/application/object.ts, src/adapters/str.ts)", () => {
  const report = new TestReport(
    "object_cases",
    "DynObject + string-path adapters + forEach + areEqual (src/application/object.ts, src/adapters/str.ts, src/application/for_each.ts, src/application/are_equal.ts)",
  );
  for (const testCase of objectCases) {
    report.beginCase(newTestTitle(testCase.testTitle));
    const got = testCase.run();
    if (got !== testCase.expected) {
      report.failCase(`expected ${JSON.stringify(testCase.expected)}, got ${JSON.stringify(got)}`);
    }
  }
  report.finish();
});
