// Dev-only test support for dyn-rt TypeScript modules (ADR 0004): the
// data-driven harness (TestReport, newTestTitle), shared fixture shapes
// mirroring go-json's misc_test.go, and access to the shared
// libs/testdata fixtures consumed by both language ports. Must only ever be
// referenced from devDependencies — never from shipped code.

export { TestReport, newTestTitle } from "./harness.js";
export * as fixtures from "./fixtures.js";
export { repoRoot, testdataPath, readTestdata, readTestdataJson } from "./testdata.js";
