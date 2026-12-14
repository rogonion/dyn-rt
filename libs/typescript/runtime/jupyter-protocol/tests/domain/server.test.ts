// Data-driven suite for the jupyter-protocol domain, server side
// (ADR 0004/0009), mirroring
// libs/rust/runtime/jupyter-protocol/tests/domain/server.rs:
// src/domain/server.ts — Channel/Header/Envelope/Message shapes and the
// msg_type vocabulary at protocol 5.4.

import { test } from "vitest";
import { TestReport, newTestTitle } from "@dyn-rt/test-support";
import { CHANNEL_ALL, Channel, MSG, PROTOCOL_VERSION, channelAsStr } from "../../src/index.ts";
import type { Header, Message } from "../../src/index.ts";

interface DomainCase {
  testTitle?: string;
  run: () => string;
  expected: string;
}

function header(): Header {
  return {
    msgId: "m-1",
    session: "s-1",
    username: "tester",
    date: "2026-01-01T00:00:00Z",
    msgType: MSG.EXECUTE_REQUEST,
    version: PROTOCOL_VERSION,
  };
}

test("domain_server_cases", () => {
  const testData: DomainCase[] = [
    {
      run: () => CHANNEL_ALL.map((c) => channelAsStr(c)).join(","),
      expected: "shell,iopub,stdin,control,heartbeat",
      testTitle: "Channel ALL wire names in order",
    },
    {
      run: () => channelAsStr(Channel.Control),
      expected: "control",
      testTitle: "channelAsStr",
    },
    {
      run: () => {
        const h = header();
        return `${h.msgId}|${h.session}|${h.msgType}|${h.version}`;
      },
      expected: "m-1|s-1|execute_request|5.4",
      testTitle: "Header carries msg_id/session/msg_type/version 5.4",
    },
    {
      run: () => {
        const message: Message = {
          envelope: {
            header: header(),
            parentHeader: null,
            metadata: {},
            content: { code: "x" },
            buffers: [new Uint8Array([1, 2, 3])],
          },
          channel: Channel.Shell,
        };
        return `${channelAsStr(message.channel)}|${message.envelope.header.msgType}|${message.envelope.parentHeader === null}|${message.envelope.buffers.length}`;
      },
      expected: "shell|execute_request|true|1",
      testTitle: "Message = envelope + channel",
    },
    {
      run: () => `${MSG.KERNEL_INFO_REQUEST}|${MSG.EXECUTE_REPLY}`,
      expected: "kernel_info_request|execute_reply",
      testTitle: "MSG vocabulary spot check",
    },
  ];
  const report = new TestReport("domain_server_cases", "jupyter-protocol domain server: wire types + msg vocabulary (src/domain/server.ts)");
  for (const testCase of testData) {
    report.beginCase(newTestTitle(testCase.testTitle));
    const got = testCase.run();
    if (got !== testCase.expected) {
      report.failCase(`expected ${JSON.stringify(testCase.expected)}, got ${JSON.stringify(got)}`);
    }
  }
  report.finish();
});
