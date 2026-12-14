// Data-driven suite for src/adapters/kernel/pattern_registry.ts (ADR 0004),
// mirroring libs/rust/runtime/md-uri-router-kernel/tests/adapters/pattern_registry.rs:
// the default UriKernelRegistry — registration (uri patterns, formats, both),
// XOR within a dimension, AND across dimensions, first-match wins, and the typed
// errors for invalid patterns / empty registrations.

import { test } from "vitest";
import { TestReport, newTestTitle } from "@dyn-rt/test-support";
import type { Uri } from "@dyn-rt/uri";
import { parse } from "@dyn-rt/uri";

import { PatternUriKernelRegistry } from "../../src/adapters/kernel/pattern_registry.ts";
import type { UriKernelRegistry } from "../../src/domain/kernel.ts";
import { MdUriRouterKernelError } from "../../src/error.ts";

function uri(input: string): Uri {
  const reference = parse(input);
  if (!("Absolute" in reference)) throw new Error("absolute");
  return reference.Absolute;
}

/** find() as an Option<String> rendered for comparison. */
function find(registry: UriKernelRegistry, input: string, format: string): string {
  return registry.find(uri(input), format) ?? "<none>";
}

interface Case {
  testTitle?: string;
  run: () => string;
  expected: string;
}

test("registry_cases", () => {
  const testData: Case[] = [
    {
      run: () => {
        const registry = new PatternUriKernelRegistry();
        registry.registerUri("dynrt://echo/**", "echo");
        return `${find(registry, "dynrt://echo/run", "toml")}|${find(registry, "dynrt://echo/a/b", "json")}|${find(registry, "dynrt://ast/inspect", "toml")}`;
      },
      expected: "echo|echo|<none>",
      testTitle: "register_uri: ** pattern matches any depth under the authority",
    },
    {
      run: () => {
        const registry = new PatternUriKernelRegistry();
        registry.registerUri("dynrt://echo/run", "echo");
        // absent ?query/#frag in the pattern = wildcard: any query/fragment matches
        return `${find(registry, "dynrt://echo/run", "toml")}|${find(registry, "dynrt://echo/run?op=run#frag", "toml")}|${find(registry, "dynrt://echo/run?op=stop", "toml")}`;
      },
      expected: "echo|echo|echo",
      testTitle: "pattern with only authority+path accepts ANY query+fragment (wildcard)",
    },
    {
      run: () => {
        const registry = new PatternUriKernelRegistry();
        registry.registerUri("dynrt://echo/run?op=run", "echo");
        return `${find(registry, "dynrt://echo/run?op=run", "toml")}|${find(registry, "dynrt://echo/run?op=stop", "toml")}`;
      },
      expected: "echo|<none>",
      testTitle: "pattern with ?query matches exactly when present",
    },
    {
      run: () => {
        const registry = new PatternUriKernelRegistry();
        registry.registerFormat("yaml", "yamlk");
        return `${find(registry, "dynrt://misc/note", "yaml")}|${find(registry, "dynrt://misc/note", "toml")}`;
      },
      expected: "yamlk|<none>",
      testTitle: "register_format: format membership, any uri",
    },
    {
      run: () => {
        const registry = new PatternUriKernelRegistry();
        registry.register(["dynrt://ast/**"], ["toml"], "ast");
        return `${find(registry, "dynrt://ast/inspect", "toml")}|${find(registry, "dynrt://ast/inspect", "json")}|${find(registry, "dynrt://echo/run", "toml")}`;
      },
      expected: "ast|<none>|<none>",
      testTitle: "both dimensions declared: AND across (uri pattern AND format)",
    },
    {
      run: () => {
        const registry = new PatternUriKernelRegistry();
        registry.register(["dynrt://a/x", "dynrt://b/y"], [], "multi");
        return `${find(registry, "dynrt://a/x", "toml")}|${find(registry, "dynrt://b/y", "json")}`;
      },
      expected: "multi|multi",
      testTitle: "XOR within uri_patterns: any one pattern matches",
    },
    {
      run: () => {
        const registry = new PatternUriKernelRegistry();
        registry.register([], ["toml", "json"], "fmt");
        return `${find(registry, "dynrt://x/1", "toml")}|${find(registry, "dynrt://x/2", "json")}|${find(registry, "dynrt://x/3", "yaml")}`;
      },
      expected: "fmt|fmt|<none>",
      testTitle: "XOR within formats: membership",
    },
    {
      run: () => {
        const registry = new PatternUriKernelRegistry();
        registry.registerUri("dynrt://h/**", "first");
        registry.registerUri("dynrt://h/special", "second");
        return `${find(registry, "dynrt://h/special", "toml")}|${find(registry, "dynrt://h/other", "toml")}`;
      },
      expected: "first|first",
      testTitle: "first matching entry wins (registration order)",
    },
    {
      run: () => {
        const registry = new PatternUriKernelRegistry();
        try {
          registry.registerUri("1bad://x", "k");
          return "no error";
        } catch (err) {
          if (err instanceof MdUriRouterKernelError && err.kind === "InvalidPattern") {
            return `InvalidPattern:${err.value}`;
          }
          return `other:${err instanceof Error ? err.message : String(err)}`;
        }
      },
      expected: "InvalidPattern:1bad://x",
      testTitle: "invalid pattern string -> InvalidPattern with the value",
    },
    {
      run: () => {
        const registry = new PatternUriKernelRegistry();
        try {
          registry.register([], [], "k");
          return "no error";
        } catch (err) {
          if (err instanceof MdUriRouterKernelError && err.kind === "InvalidRegistration") {
            return "InvalidRegistration";
          }
          return `other:${err instanceof Error ? err.message : String(err)}`;
        }
      },
      expected: "InvalidRegistration",
      testTitle: "empty registration (no pattern, no format) -> InvalidRegistration",
    },
    {
      run: () => {
        const registry = new PatternUriKernelRegistry();
        registry.registerUri("dynrt://echo/**", "echo");
        return `${registry.len()}|${registry.isEmpty()}`;
      },
      expected: "1|false",
      testTitle: "len/is_empty",
    },
  ];
  const report = new TestReport("registry_cases", "md-uri-router-kernel adapters: PatternUriKernelRegistry register/find (src/adapters/kernel/pattern_registry.ts)");
  for (const testCase of testData) {
    report.beginCase(newTestTitle(testCase.testTitle));
    const got = testCase.run();
    if (got !== testCase.expected) {
      report.failCase(`expected ${JSON.stringify(testCase.expected)}, got ${JSON.stringify(got)}`);
    }
  }
  report.finish();
});
