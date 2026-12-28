// Data-driven suite for src/adapters/server/dispatch.ts (ADR 0004/0009), port
// of libs/rust/runtime/jupyter-server/tests/adapters/dispatch.rs: status/reply
// envelope builders and execute_request content parsing.

import { test } from "vitest";
import { TestReport, newTestTitle } from "@dyn-rt/test-support";
import { MSG, channelAsStr } from "@dyn-rt/jupyter-protocol";
import { stableString } from "@dyn-rt/reflect";
import { executeRequestOf, kernelInfoReply, statusMessage } from "../../src/index.ts";
import type { KernelInfo, LanguageInfo } from "../../src/index.ts";
import { errorMessageOf, executeRequestMsg, kernelInfoRequestMsg } from "../common.ts";

interface DispatchCase {
  testTitle?: string;
  run: () => Promise<string>;
  expected: string;
}

function stubInfo(): KernelInfo {
  const languageInfo: LanguageInfo = {
    name: "stub",
    version: "0.1",
    mimetype: "text/plain",
    fileExtension: ".stub",
  };
  return {
    protocolVersion: "5.4",
    implementation: "stub",
    languageInfo,
    banner: "b",
  };
}

test("dispatch_cases", async () => {
  const testData: DispatchCase[] = [
    {
      run: async () => {
        const req = executeRequestMsg("# code", "cell-1");
        const status = statusMessage(req, "busy");
        return `${channelAsStr(status.channel)}|${status.envelope.header.msgType}|${status.envelope.parentHeader?.msgId === req.envelope.header.msgId}`;
      },
      expected: "iopub|status|true",
      testTitle: "status_message: iopub status parented to the request",
    },
    {
      run: async () => {
        const req = kernelInfoRequestMsg();
        const reply = kernelInfoReply(req, stubInfo());
        const content = stableString(reply.envelope.content);
        return `${channelAsStr(reply.channel)}|${reply.envelope.header.msgType}|${content.includes("stub-kernel") || content.includes("stub")}`;
      },
      expected: "shell|kernel_info_reply|true",
      testTitle: "kernel_info_reply: shell reply with kernel info content",
    },
    {
      run: async () => {
        const req = executeRequestMsg("# run\n", "code-0002");
        const parsed = executeRequestOf(req);
        return `${parsed.code.trim()}|${parsed.cellId}|${parsed.storeHistory}`;
      },
      expected: "# run|code-0002|true",
      testTitle: "execute_request_of parses code + cell_id + flags",
    },
    {
      run: async () => {
        const req = executeRequestMsg("# run", "c1");
        req.envelope.content = 42; // Rust: box_reflect(42i64)
        return await await errorMessageOf(async () => executeRequestOf(req));
      },
      expected: "invalid request: execute_request content is not a map",
      testTitle: "execute_request_of rejects non-map content",
    },
    {
      run: async () => MSG.EXECUTE_REQUEST,
      expected: "execute_request",
      testTitle: "msg type constant sanity",
    },
  ];
  const report = new TestReport("dispatch_cases", "jupyter-server adapters dispatch: envelopes + execute_request parsing (src/adapters/server/dispatch.ts)");
  for (const testCase of testData) {
    report.beginCase(newTestTitle(testCase.testTitle));
    const got = await testCase.run();
    if (got !== testCase.expected) {
      report.failCase(`expected ${JSON.stringify(testCase.expected)}, got ${JSON.stringify(got)}`);
    }
  }
  report.finish();
});
