// Data-driven suite for the PathRegistry port + default adapter (ADR 0004/0009):
// tests src/domain/registry.ts, src/application/registry.ts and
// src/adapters/jsonpath_registry.ts — mirrors tests/application/registry.rs and
// tests/adapters/jsonpath_registry.rs of libs/rust/jsonpath.

import { test } from "vitest";
import { TestReport, newTestTitle } from "@dyn-rt/test-support";
import { JsonPathRegistry, PathPattern, PathRegistryError, RegexPathTokenizer, SetMode, parsePath, registerPath } from "../src/index.ts";

interface RegistryCase {
  testTitle?: string;
  run: () => unknown;
  expected: unknown;
}

const tokenizer = new RegexPathTokenizer();
const pattern = (path: string): PathPattern => PathPattern.new(parsePath(tokenizer, path));

const registryCases: RegistryCase[] = [
  {
    testTitle: "registerPath parses and stores the canonical pattern",
    run: () => {
      const registry = new JsonPathRegistry<string>();
      registerPath(tokenizer, registry, "byName", "$['a']['b']", "v1", SetMode.FailIfExists);
      // $['a']['b'] and $.a.b are the SAME canonical pattern -> registering
      // the dot form under another name errors
      try {
        registerPath(tokenizer, registry, "alias", "$.a.b", "v3", SetMode.FailIfExists);
        return "no-throw";
      } catch (err) {
        return `${registry.get("byName")?.value}:${registry.len()}:${(err as PathRegistryError).kind}`;
      }
    },
    expected: "v1:1:AlreadyExists",
  },
  {
    testTitle: "a path without a root is invalid at registration",
    run: () => {
      try {
        registerPath(tokenizer, new JsonPathRegistry<string>(), "bad", "a.b", "v", SetMode.FailIfExists);
        return "no-throw";
      } catch (err) {
        return (err as PathRegistryError).kind;
      }
    },
    expected: "InvalidPath",
  },
  {
    testTitle: "filter selectors are rejected as invalid",
    run: () => {
      try {
        pattern("$.a[?(@.b > 1)]");
        return "no-throw";
      } catch (err) {
        return (err as PathRegistryError).kind;
      }
    },
    expected: "InvalidPath",
  },
  {
    testTitle: "set/get roundtrip keeps insertion order",
    run: () => {
      const registry = new JsonPathRegistry<number>();
      registry.set("one", pattern("$.one"), 1, SetMode.FailIfExists);
      registry.set("two", pattern("$.two"), 2, SetMode.FailIfExists);
      registry.set("three", pattern("$.three"), 3, SetMode.FailIfExists);
      return `${registry.names().join(",")}:${registry.get("two")?.value}:${registry.len()}:${registry.isEmpty()}`;
    },
    expected: "one,two,three:2:3:false",
  },
  {
    testTitle: "FailIfExists on a duplicate name errors; Override replaces in place",
    run: () => {
      const registry = new JsonPathRegistry<number>();
      registry.set("one", pattern("$.one"), 1, SetMode.FailIfExists);
      let failKind = "none";
      try {
        registry.set("one", pattern("$.one"), 9, SetMode.FailIfExists);
      } catch (err) {
        failKind = (err as PathRegistryError).kind;
      }
      registry.set("one", pattern("$.one"), 9, SetMode.Override);
      return `${failKind}:${registry.get("one")?.value}:${registry.len()}:${registry.names().join(",")}`;
    },
    expected: "AlreadyExists:9:1:one",
  },
  {
    testTitle: "a canonical path owned by another name is always an error",
    run: () => {
      const registry = new JsonPathRegistry<number>();
      registry.set("one", pattern("$.one"), 1, SetMode.FailIfExists);
      try {
        registry.set("two", pattern("$['one']"), 2, SetMode.Override);
        return "no-throw";
      } catch (err) {
        return (err as PathRegistryError).kind;
      }
    },
    expected: "AlreadyExists",
  },
  {
    testTitle: "findCanonical resolves by canonical path; remove prunes registry AND index",
    run: () => {
      const registry = new JsonPathRegistry<number>();
      registry.set("one", pattern("$.one"), 1, SetMode.FailIfExists);
      registry.set("two", pattern("$.one.two"), 2, SetMode.FailIfExists);
      const byCanonical = registry.findCanonical("$.one")?.name;
      const removed = registry.remove("one");
      return `${byCanonical}:${removed?.name}:${registry.len()}:${registry.lineage().linear().join(",")}`;
    },
    expected: "one:one:1:two",
  },
  {
    testTitle: "Override with a changed canonical path re-keys the index (remove+set)",
    run: () => {
      const registry = new JsonPathRegistry<number>();
      registry.set("one", pattern("$.one"), 1, SetMode.FailIfExists);
      registry.set("one", pattern("$.uno"), 2, SetMode.Override);
      return `${registry.findCanonical("$.one") === undefined}:${registry.findCanonical("$.uno")?.value}:${registry.lineage().linear().join(",")}`;
    },
    expected: "true:2:one",
  },
];

test("registry cases (src/domain/registry.ts + adapters/jsonpath_registry.ts)", () => {
  const report = new TestReport(
    "registry_cases",
    "PathRegistry port + JsonPathRegistry adapter + registerPath (src/domain/registry.ts, src/application/registry.ts, src/adapters/jsonpath_registry.ts)",
  );
  for (const testCase of registryCases) {
    report.beginCase(newTestTitle(testCase.testTitle));
    const got = testCase.run();
    if (got !== testCase.expected) {
      report.failCase(`expected ${JSON.stringify(testCase.expected)}, got ${JSON.stringify(got)}`);
    }
  }
  report.finish();
});
