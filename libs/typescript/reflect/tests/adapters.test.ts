// Data-driven suite for the reflect adapters (ADR 0004/0009):
// tests src/adapters/built_in/* (per-kind ops) and
// src/adapters/extensions/deser.ts (JSON/YAML/TOML text -> value tree).

import { test } from "vitest";
import { TestReport, newTestTitle } from "@dyn-rt/test-support";
import { adapters } from "../src/index.ts";
import { ReflectError } from "../src/index.ts";

interface AdapterCase {
  testTitle?: string;
  run: () => unknown;
  expected: unknown;
}

const adapterCases: AdapterCase[] = [
  // --- built_in per-kind ops --------------------------------------------------
  {
    testTitle: "scalar accessors discriminate by primitive type",
    run: () =>
      [
        adapters.builtIn.scalar.scalarNumber("x"),
        adapters.builtIn.scalar.scalarNumber(1.5),
        adapters.builtIn.scalar.scalarBool(true),
        adapters.builtIn.scalar.scalarString("s"),
        adapters.builtIn.scalar.scalarBigint(1n),
      ]
        .map((v) => String(v))
        .join(","),
    expected: "undefined,1.5,true,s,1",
  },
  {
    testTitle: "sequence set grows with undefined",
    run: () => {
      const s: unknown[] = [1];
      adapters.builtIn.sequence.seqSet(s, 2, "x");
      return JSON.stringify(s);
    },
    expected: '[1,null,"x"]',
  },
  {
    testTitle: "sequence delete splices",
    run: () => {
      const s = [1, 2, 3];
      adapters.builtIn.sequence.seqDeleteIndex(s, 1);
      return JSON.stringify(s);
    },
    expected: "[1,3]",
  },
  {
    testTitle: "map delete reports absence",
    run: () => {
      const m = { a: 1 };
      return `${adapters.builtIn.map.mapDelete(m, "a")}:${adapters.builtIn.map.mapDelete(m, "a")}:${adapters.builtIn.map.mapContainsKey(m, "a")}`;
    },
    expected: "true:false:false",
  },
  {
    testTitle: "enum adapter detects compiled TS enum objects",
    run: () => {
      // the erasable form of a compiled numeric TS enum (no `enum` keyword —
      // Node must run these sources directly, type stripping only)
      const Color = { 0: "Red", 1: "Green", Red: 0, Green: 1 } as const;
      return `${adapters.builtIn.enumAdapter.isTsEnumObject(Color)}:${adapters.builtIn.enumAdapter.isTsEnumObject({ a: 1 })}`;
    },
    expected: "true:false",
  },
  {
    testTitle: "unknown clone clones Date/Map/Set/RegExp",
    run: () => {
      const d = new Date(1);
      const m = new Map([["k", 1]]);
      const c = adapters.builtIn.unknown.cloneUnknown;
      return `${c(d) instanceof Date}:${c(m) instanceof Map && (c(m) as Map<string, number>).get("k")}:${c(new Set([1])) instanceof Set}:${c(/x/g) instanceof RegExp}`;
    },
    expected: "true:1:true:true",
  },

  // --- extensions/deser --------------------------------------------------------
  { testTitle: "fromJsonStr parses JSON text", run: () => JSON.stringify(adapters.extensions.fromJsonStr('{"a":[1,2]}')), expected: '{"a":[1,2]}' },
  {
    testTitle: "fromJsonStr error is ReflectError.DeserializationFailed",
    run: () => {
      try {
        adapters.extensions.fromJsonStr("{nope");
        return "no-throw";
      } catch (err) {
        return err instanceof ReflectError ? err.kind : String(err);
      }
    },
    expected: "DeserializationFailed",
  },
  { testTitle: "fromYamlStr normalized gives the JSON tree shape", run: () => JSON.stringify(adapters.extensions.fromYamlStr("a: 1\nb:\n  - x\n", false)), expected: '{"a":1,"b":["x"]}' },
  {
    testTitle: "fromYamlStr native keeps YAML scalars (timestamp stays a Date)",
    run: () => {
      const v = adapters.extensions.fromYamlStr("t: 2024-01-02T03:04:05Z\n", true) as { t: unknown };
      return v.t instanceof Date;
    },
    expected: true,
  },
  { testTitle: "fromTomlStr normalized gives the JSON tree shape", run: () => JSON.stringify(adapters.extensions.fromTomlStr('a = 1\n[b]\nc = "x"\n', false)), expected: '{"a":1,"b":{"c":"x"}}' },
  {
    testTitle: "fromTomlStr native keeps TOML datetimes as Date",
    run: () => {
      const v = adapters.extensions.fromTomlStr("t = 2024-01-02T03:04:05Z\n", true) as { t: unknown };
      return v.t instanceof Date;
    },
    expected: true,
  },
  { testTitle: "fromStrByFormat dispatches on format", run: () => JSON.stringify(adapters.extensions.fromStrByFormat("[1, 2]", "json")), expected: "[1,2]" },
];

test("adapter cases (src/adapters/*)", () => {
  const report = new TestReport("adapter_cases", "built_in per-kind ops + extensions/deser (src/adapters/*)");
  for (const testCase of adapterCases) {
    report.beginCase(newTestTitle(testCase.testTitle));
    const got = testCase.run();
    if (got !== testCase.expected) {
      report.failCase(`expected ${JSON.stringify(testCase.expected)}, got ${JSON.stringify(got)}`);
    }
  }
  report.finish();
});
