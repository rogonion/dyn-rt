# @dyn-rt/test-support

Dev-only test support for the dyn-rt TypeScript modules (ADR 0004): the
data-driven harness, shared fixture shapes, and access to the canonical
`libs/testdata` fixtures. **Must only ever be a devDependency — never
imported from shipped code.** Port of `libs/rust/test-support`.

Features:

- `TestReport` + `newTestTitle` — one `test(...)` loop per suite over an in-code case table; every case carries a `testTitle`; the report logs one PASS/FAIL line per case and throws once at `finish()` with all failures (expected vs got)
- `fixtures` — shared test shapes mirroring go-json's `object/misc_test.go` (`User`, `Address`, `Employee`, `ComplexData`, …) as plain classes plus `sample*()` builders, reused by manipulation and metadatamodel suites
- `testdataPath` / `readTestdata` / `readTestdataJson` / `repoRoot` — read the shared fixtures in `<repo>/libs/testdata` (markdown, uri, nbformat `.ipynb`, per-kernel notebooks) so the TS and Rust ports run the _same_ fixture files

Use cases:

- writing a data-driven suite in any module: build a case table in `tests/`, loop it through a `TestReport`, and every run prints full coverage
- cross-language conformance: point both ports at the same `libs/testdata` files

## Contents

- [@dyn-rt/test-support](#dyn-rt-test-support)
  - [Contents](#contents)
  - [`src/harness.ts`](#srcharnessts)
  - [`src/fixtures.ts`](#srcfixturests)
  - [`src/testdata.ts`](#srctestdatats)
  - [`src/index.ts`](#srcindexts)

## `src/harness.ts`

The suite harness: `TestReport` (`new(suiteTitle, description)`,
`abortOnFailure()`, `beginCase(title)`, `failCase(detail)`, `pass(title)`,
`fail(title, detail)`, `finish()` / `finishWithTotal(total)`) and
`newTestTitle(testTitle?)` (renders `[[[ title ]]]` or `(untitled case)`).

### Example

```ts
import { test } from "vitest";
import { TestReport, newTestTitle } from "@dyn-rt/test-support";

const cases = [{ testTitle: "adds", a: 1, b: 2, expected: 3 }];

test("add cases (src/harness.ts)", () => {
  const report = new TestReport("add_cases", "addition (src/harness.ts)");
  for (const c of cases) {
    report.beginCase(newTestTitle(c.testTitle));
    if (c.a + c.b !== c.expected) report.failCase(`expected ${c.expected}, got ${c.a + c.b}`);
  }
  report.finish();
});
```

## `src/fixtures.ts`

Shared reflected shapes as plain classes (TS reflects class instances by
prototype): `User`, `Product`, `Address`, `UserProfile`, `UserProfile2`,
`Employee`, `Company`, `NestedItem`, `Circle`, `Square`, `ShapeEnum`,
`UserWithAddress`, `ComplexDataItem`, `ComplexData`, plus `sampleUser()`,
`sampleAddress()`, … builders.

### Example

```ts
import { fixtures } from "@dyn-rt/test-support";

const user = fixtures.sampleUser();
// user.ID === 1, user.Name === "amy"
```

## `src/testdata.ts`

Resolves and reads the canonical fixtures under `<repo>/libs/testdata`:
`repoRoot()`, `testdataPath(...segments)`, `readTestdata(...segments)`,
`readTestdataJson(...segments)`.

### Example

```ts
import { readTestdataJson, testdataPath } from "@dyn-rt/test-support";

const nb = readTestdataJson("nbformat", "minimal.ipynb") as { nbformat: number };
// nb.nbformat === 4; testdataPath("markdown", "mega.md") is the shared md fixture
```

## `src/index.ts`

Re-exports the harness, `fixtures`, and the testdata accessors.

Part of [dyn-rt](https://github.com/rogonion/dyn-rt). License: MIT (see LICENSE).
