// Shared testdata access for dyn-rt TypeScript suites: the canonical fixtures
// live ONCE in <repo>/libs/testdata (markdown, uri, uri-matcher, nbformat,
// per-kernel .ipynb, ...) and BOTH language ports consume the same files, so
// conformance is by construction (ADR 0004 tier 2). Dev-only: reading local
// fixture files is fine, no network/subprocess.

import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";

/**
 * Absolute path of the repo root, derived from this file's location
 * (`<root>/libs/typescript/test-support/src/testdata.ts`).
 */
export function repoRoot(): string {
  return fileURLToPath(new URL("../../../../", import.meta.url));
}

/**
 * Absolute path of a shared fixture under `<root>/libs/testdata`, e.g.
 * `testdataPath("nbformat", "minimal.ipynb")`.
 */
export function testdataPath(...segments: string[]): string {
  return `${repoRoot()}/libs/testdata/${segments.join("/")}`;
}

/** Read a shared fixture as UTF-8 text. */
export function readTestdata(...segments: string[]): string {
  return readFileSync(testdataPath(...segments), "utf8");
}

/** Read a shared fixture and parse it as JSON (e.g. `.ipynb` notebooks). */
export function readTestdataJson(...segments: string[]): unknown {
  return JSON.parse(readTestdata(...segments)) as unknown;
}
