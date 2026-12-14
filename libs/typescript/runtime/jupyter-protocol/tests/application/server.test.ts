// Data-driven suite for the jupyter-protocol application, server side
// (ADR 0004/0009), mirroring
// libs/rust/runtime/jupyter-protocol/tests/application/server.rs:
// src/application/server.ts — execute_request parsing (code + cell_id + flags
// only), envelope reply construction, the unsigned default signer, and
// id/date helpers.

import { test } from "vitest";
import { TestReport, newTestTitle } from "@dyn-rt/test-support";
import { asMap, mapLength, scalarNumber } from "@dyn-rt/reflect";
import { MSG, UnsignedSigner, channelAsStr, executeRequest, kernelInfoRequest, newHeader, newMsgId, parseExecuteRequest, replyEnvelope, systemDateIso8601 } from "../../src/index.ts";
import type { Envelope, JupyterProtocolError } from "../../src/index.ts";
import { fullExecuteContent } from "../common.ts";

interface AppCase {
  testTitle?: string;
  run: () => string;
  expected: string;
}

function requestEnvelope(): Envelope {
  return {
    header: newHeader(MSG.EXECUTE_REQUEST, "session-1", "tester"),
    parentHeader: null,
    metadata: {},
    content: fullExecuteContent(),
    buffers: [],
  };
}

const ISO_DATE_RE = /^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}Z$/;
const MSG_ID_RE = /^msg-[0-9a-f]{16}$/;

test("application_server_cases", () => {
  const testData: AppCase[] = [
    {
      run: () => {
        const req = parseExecuteRequest(fullExecuteContent());
        return `${req.code.trim()}|${req.cellId}|${req.silent}|${req.storeHistory}|${req.allowStdin}|${req.stopOnError}|${scalarNumber(req.userExpressions["x"])}`;
      },
      expected: "# run|code-1|false|true|false|true|1",
      testTitle: "execute_request: full content parses to code + cell_id + flags",
    },
    {
      run: () => {
        const req = parseExecuteRequest({ code: "print(1)" });
        return `${req.code}|${req.cellId === null}|${req.silent}|${req.storeHistory}|${req.allowStdin}|${req.stopOnError}`;
      },
      expected: "print(1)|true|false|true|true|true",
      testTitle: "execute_request: code-only content gets protocol defaults, no cell_id",
    },
    {
      run: () => {
        try {
          parseExecuteRequest({});
          return "unexpected ok";
        } catch (e) {
          return (e as JupyterProtocolError).message;
        }
      },
      expected: 'invalid envelope: execute_request content is missing the "code" string',
      testTitle: "execute_request: missing code is an error",
    },
    {
      run: () => {
        const parent = requestEnvelope();
        const parentId = parent.header.msgId;
        const reply = replyEnvelope(parent, MSG.EXECUTE_REPLY, {});
        return `${reply.header.msgType}|${reply.header.session}|${reply.parentHeader?.msgId === parentId}|${reply.header.msgId !== parentId}|${reply.header.version}`;
      },
      expected: "execute_reply|session-1|true|true|5.4",
      testTitle: "reply_envelope: same session, parent header linked, fresh msg id",
    },
    {
      run: () => {
        const signer = new UnsignedSigner();
        const sig = signer.signature([new Uint8Array([97]), new Uint8Array([98])]);
        return `${sig.length === 0}|${signer.verify([new Uint8Array([97])], sig)}`;
      },
      expected: "true|true",
      testTitle: "UnsignedSigner: empty signature, verify always true",
    },
    {
      run: () => {
        const date = systemDateIso8601();
        // ISO 8601 UTC shape: YYYY-MM-DDTHH:MM:SSZ
        const shapeOk = date.length === 20 && date[4] === "-" && date[7] === "-" && date[10] === "T" && date[13] === ":" && date[16] === ":" && date[19] === "Z";
        return `${shapeOk}|len=${date.length}`;
      },
      expected: "true|len=20",
      testTitle: "system_date_iso8601: RFC 3339 UTC shape",
    },
    {
      run: () => {
        const first = newMsgId();
        const second = newMsgId();
        return `${MSG_ID_RE.test(first)}|${first !== second}`;
      },
      expected: "true|true",
      testTitle: "new_msg_id: msg-<16 hex digits>, unique per call",
    },
    {
      run: () => {
        const h = newHeader(MSG.KERNEL_INFO_REQUEST, "sess", "user");
        return `${h.msgType}|${h.session}|${h.username}|${h.version}|${ISO_DATE_RE.test(h.date)}`;
      },
      expected: "kernel_info_request|sess|user|5.4|true",
      testTitle: "new_header: msg_type/session/username, version 5.4, ISO date",
    },
    {
      run: () => {
        const message = executeRequest("print(1)", "cell-9", "sess", "user");
        const content = asMap(message.envelope.content);
        const req = parseExecuteRequest(content ?? {});
        return `${channelAsStr(message.channel)}|${message.envelope.header.msgType}|${message.envelope.parentHeader === null}|${req.code}|${req.cellId}|${req.silent}|${req.storeHistory}|${req.allowStdin}|${req.stopOnError}|${mapLength(req.userExpressions)}`;
      },
      expected: "shell|execute_request|true|print(1)|cell-9|false|true|true|true|0",
      testTitle: "execute_request: build -> parse round trip with protocol defaults",
    },
    {
      run: () => {
        const message = kernelInfoRequest("sess", "user");
        return `${channelAsStr(message.channel)}|${message.envelope.header.msgType}|${mapLength(asMap(message.envelope.content) ?? {})}`;
      },
      expected: "shell|kernel_info_request|0",
      testTitle: "kernel_info_request: shell channel, empty content map",
    },
  ];
  const report = new TestReport("application_server_cases", "jupyter-protocol application server: execute_request/envelope/signer (src/application/server.ts)");
  for (const testCase of testData) {
    report.beginCase(newTestTitle(testCase.testTitle));
    const got = testCase.run();
    if (got !== testCase.expected) {
      report.failCase(`expected ${JSON.stringify(testCase.expected)}, got ${JSON.stringify(got)}`);
    }
  }
  report.finish();
});
