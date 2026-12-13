// Data-driven suite for the reflect application layer (ADR 0004/0009):
// tests src/application.ts — reflectClone, reflectZero, reflectApply,
// stableString, areEqual, children, and the per-kind accessors re-exported
// from the built_in adapters.

import { test } from "vitest";
import { TestReport, newTestTitle, fixtures } from "@dyn-rt/test-support";
import { areEqual, asClass, asMap, asSequence, children, classFieldNames, mapKeys, reflectApply, reflectClone, reflectZero, seqLength, stableString, typeKeyOf } from "../src/index.js";
import { ReflectError } from "../src/index.js";

interface AppCase {
  testTitle?: string;
  run: () => unknown;
  expected: unknown;
}

const appCases: AppCase[] = [
  // --- accessors -----------------------------------------------------------
  { testTitle: "asSequence/asMap/asClass return undefined on kind mismatch", run: () => [asSequence({}), asMap([]), asClass({})].map((v) => v === undefined).join(","), expected: "true,true,true" },
  {
    testTitle: "sequence accessors: length/get",
    run: () => {
      const s = [1, 2];
      return `${seqLength(s)}:${s[1]}`;
    },
    expected: "2:2",
  },
  {
    testTitle: "map keys in insertion order",
    run: () => {
      const m = { b: 1, a: 2 };
      return mapKeys(m).join(",");
    },
    expected: "b,a",
  },
  { testTitle: "class field names are own enumerable keys", run: () => classFieldNames(fixtures.sampleUser()).join(","), expected: "ID,Name,Email" },

  // --- reflectClone ---------------------------------------------------------
  {
    testTitle: "clone of a map is deep (mutating the clone leaves the source)",
    run: () => {
      const src = { a: [1, 2], b: { c: 3 } };
      const c = reflectClone(src);
      (c.a as number[]).push(9);
      (c.b as { c: number }).c = 0;
      return `${src.a.length}:${src.b.c}`;
    },
    expected: "2:3",
  },
  {
    testTitle: "clone of a class instance keeps the prototype and clones fields",
    run: () => {
      const u = fixtures.sampleUser();
      const c = reflectClone(u);
      return `${c instanceof fixtures.User}:${c.Name}:${c === u}`;
    },
    expected: "true:amy:false",
  },
  {
    testTitle: "clone of a sequence is ELEMENT-WISE (each element's own concrete type)",
    run: () => {
      const src = [fixtures.sampleUser(), fixtures.sampleProduct()];
      const c = reflectClone(src);
      return `${c[0] instanceof fixtures.User}:${c[1] instanceof fixtures.Product}:${c[0] === src[0]}`;
    },
    expected: "true:true:false",
  },
  {
    testTitle: "clone of a Date is a new Date",
    run: () => {
      const d = new Date(1000);
      const c = reflectClone(d);
      return `${c instanceof Date}:${c.getTime()}:${c === d}`;
    },
    expected: "true:1000:false",
  },

  // --- reflectZero ----------------------------------------------------------
  {
    testTitle: "zero of scalars by primitive kind",
    run: () => [reflectZero(1), reflectZero(1n), reflectZero(true), reflectZero("s"), reflectZero(null), reflectZero(undefined)].map((v) => String(v)).join(","),
    expected: "0,0,false,,null,undefined",
  },
  {
    testTitle: "zero of containers",
    run: () => {
      const z = [reflectZero([1]), reflectZero({})];
      return `${JSON.stringify(z[0])}:${JSON.stringify(z[1])}`;
    },
    expected: "[]:{}",
  },
  {
    testTitle: "zero of a class instance keeps prototype, zeroes fields",
    run: () => {
      const z = reflectZero(fixtures.sampleUser()) as fixtures.User;
      return `${z instanceof fixtures.User}:${z.ID}:${z.Name}`;
    },
    expected: "true:0:",
  },

  // --- reflectApply ---------------------------------------------------------
  {
    testTitle: "apply into a map replaces present keys and removes absent ones",
    run: () => {
      const target = { a: 1, b: 2 };
      reflectApply(target, { b: 3, c: 4 });
      return JSON.stringify(target);
    },
    expected: '{"b":3,"c":4}',
  },
  {
    testTitle: "apply into a class instance keeps the prototype",
    run: () => {
      const target = fixtures.sampleUser();
      reflectApply(target, { ID: 9, Name: "bob", Email: "b@x" });
      return `${target instanceof fixtures.User}:${target.ID}:${target.Name}`;
    },
    expected: "true:9:bob",
  },
  {
    testTitle: "apply into a sequence sets elements and length",
    run: () => {
      const target = [1, 2, 3];
      reflectApply(target, [7, 8]);
      return JSON.stringify(target);
    },
    expected: "[7,8]",
  },
  {
    testTitle: "apply with a shape mismatch throws ReflectError.ShapeMismatch",
    run: () => {
      try {
        reflectApply({ a: 1 }, [1]);
        return "no-throw";
      } catch (err) {
        return err instanceof ReflectError ? err.kind : String(err);
      }
    },
    expected: "ShapeMismatch",
  },

  // --- stableString ---------------------------------------------------------
  { testTitle: "stableString of scalars", run: () => [stableString(true), stableString(42), stableString(3n), stableString("hi"), stableString(null)].join("|"), expected: "true|42|3|hi|null" },
  { testTitle: "stableString of containers", run: () => `${stableString([1, "a"])} ${stableString({ b: 2, a: [1] })}`, expected: "[1|a] {b:2,a:[1]}" },
  { testTitle: "stableString of a class instance is Name#{...}", run: () => stableString(fixtures.sampleUser()), expected: "User#{ID:1,Name:amy,Email:amy@example.com}" },
  { testTitle: "stableString of a Date is ISO", run: () => stableString(new Date(0)), expected: "1970-01-01T00:00:00.000Z" },

  // --- areEqual / children ---------------------------------------------------
  {
    testTitle: "areEqual is deep and prototype-aware",
    run: () =>
      [
        areEqual({ a: [1, { b: 2 }] }, { a: [1, { b: 2 }] }),
        areEqual(fixtures.sampleUser(), fixtures.sampleUser()),
        areEqual(new fixtures.User(), fixtures.sampleUser()),
        areEqual([1], [1, 2]),
        areEqual(new Date(5), new Date(5)),
        areEqual(1, "1"),
      ].join(","),
    expected: "true,true,false,false,true,false",
  },
  {
    testTitle: "children of map/sequence, none for scalars",
    run: () => {
      const m = children({ a: 1, b: 2 });
      const s = children([1, 2]);
      return `${m.length}:${s.length}:${children(1).length}`;
    },
    expected: "2:2:0",
  },
  {
    testTitle: "typeKeyOf drives the key-router type processor",
    run: () => [typeKeyOf({}), typeKeyOf([]), typeKeyOf(fixtures.sampleEmployee()), typeKeyOf("x")].join(","),
    expected: "map,sequence,Employee,string",
  },
];

test("application cases (src/application.ts)", () => {
  const report = new TestReport("application_cases", "reflectClone/reflectZero/reflectApply/stableString/areEqual (src/application.ts)");
  for (const testCase of appCases) {
    report.beginCase(newTestTitle(testCase.testTitle));
    const got = testCase.run();
    if (got !== testCase.expected) {
      report.failCase(`expected ${JSON.stringify(testCase.expected)}, got ${JSON.stringify(got)}`);
    }
  }
  report.finish();
});
