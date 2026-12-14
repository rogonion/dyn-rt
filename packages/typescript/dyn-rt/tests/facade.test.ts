// Facade smoke suite (ADR 0003/0004): every module is reachable both as a
// subpath export (`@dyn-rt/dyn-rt/<module>`) and as a namespace on the root
// (`@dyn-rt/dyn-rt`), and each exposes a known entrypoint.

import { test } from "vitest";
import { TestReport, newTestTitle } from "@dyn-rt/test-support";
import * as root from "../src/index.ts";

interface FacadeCase {
  testTitle: string;
  subpath: string;
  namespace: string;
  knownExport: string;
}

const cases: FacadeCase[] = [
  { testTitle: "reflect", subpath: "reflect", namespace: "reflect", knownExport: "reflectClone" },
  { testTitle: "jsonpath", subpath: "jsonpath", namespace: "jsonpath", knownExport: "parsePath" },
  { testTitle: "manipulation", subpath: "manipulation", namespace: "manipulation", knownExport: "DynObject" },
  { testTitle: "metadatamodel", subpath: "metadatamodel", namespace: "metadatamodel", knownExport: "core" },
  { testTitle: "markdown", subpath: "markdown", namespace: "markdown", knownExport: "MicromarkParser" },
  { testTitle: "uri", subpath: "uri", namespace: "uri", knownExport: "parse" },
  { testTitle: "uri-matcher", subpath: "uri-matcher", namespace: "uri_matcher", knownExport: "matchesStr" },
  { testTitle: "md-directive", subpath: "md-directive", namespace: "md_directive", knownExport: "extract" },
  { testTitle: "jupyter-protocol", subpath: "jupyter-protocol", namespace: "jupyter_protocol", knownExport: "validateNotebook" },
  { testTitle: "jupyter-server", subpath: "jupyter-server", namespace: "jupyter_server", knownExport: "DefaultJupyterServer" },
  { testTitle: "jupyter-client", subpath: "jupyter-client", namespace: "jupyter_client", knownExport: "DefaultJupyterClient" },
  { testTitle: "md-uri-router-kernel", subpath: "md-uri-router-kernel", namespace: "md_uri_router_kernel", knownExport: "DefaultMdUriRouterKernel" },
  { testTitle: "fn-kernel", subpath: "fn-kernel", namespace: "fn_kernel", knownExport: "DefaultFnRegistry" },
  { testTitle: "key-router-kernel", subpath: "key-router-kernel", namespace: "key_router_kernel", knownExport: "KeyRegistry" },
  { testTitle: "manipulation-kernel", subpath: "manipulation-kernel", namespace: "manipulation_kernel", knownExport: "registerManipulation" },
  { testTitle: "stack", subpath: "stack", namespace: "stack", knownExport: "composeDefaultStack" },
  { testTitle: "js-eval-kernel", subpath: "js-eval-kernel", namespace: "js_eval_kernel", knownExport: "DefaultJsEvalKernel" },
];

test("facade subpath + namespace exports (ADR 0003)", async () => {
  const report = new TestReport("facade_subpath_exports", "every module reachable as @dyn-rt/dyn-rt/<module> and as a root namespace (packages/typescript/dyn-rt/src)");
  for (const c of cases) {
    report.beginCase(newTestTitle(c.testTitle));
    const sub = (await import(`@dyn-rt/dyn-rt/${c.subpath}`)) as Record<string, unknown>;
    if (typeof sub[c.knownExport] !== "function" && typeof sub[c.knownExport] !== "object") {
      report.failCase(`subpath @dyn-rt/dyn-rt/${c.subpath} missing export ${c.knownExport}`);
      continue;
    }
    const ns = (root as unknown as Record<string, Record<string, unknown>>)[c.namespace];
    if (ns === undefined || ns[c.knownExport] === undefined) {
      report.failCase(`root namespace ${c.namespace} missing export ${c.knownExport}`);
    }
  }
  report.finish();
});
