// Data-driven suite for src/adapters/server/kernel_manager.ts (ADR 0004/0009),
// port of libs/rust/runtime/jupyter-server/tests/adapters/kernel_manager.rs:
// DefaultKernelManager — start/list/get/interrupt/restart/shutdown, channel
// connect, and dispatch (busy/idle wrapping, kernel_info auto-reply).

import { test } from "vitest";
import { TestReport, newTestTitle } from "@dyn-rt/test-support";
import { MSG } from "@dyn-rt/jupyter-protocol";
import { DefaultKernelManager } from "../../src/index.ts";
import { debugOption, debugVec, errorMessageOf, executeRequestMsg, kernelInfoRequestMsg, okOf, StubProvisioner, testCtx } from "../common.ts";

interface KernelManagerCase {
  testTitle?: string;
  run: () => string;
  expected: string;
}

function manager(): DefaultKernelManager {
  return new DefaultKernelManager(StubProvisioner.new(["dynrt", "stub"]));
}

test("kernel_manager_cases", () => {
  const testData: KernelManagerCase[] = [
    {
      run: () => {
        const m = manager();
        const k = m.startKernel("dynrt", undefined);
        return `${k.name}|${k.executionState}|${m.listKernels().length}`;
      },
      expected: "dynrt|idle|1",
      testTitle: "start_kernel registers an idle kernel",
    },
    {
      run: () => {
        const m = manager();
        return errorMessageOf(() => m.startKernel("nope", undefined));
      },
      expected: "unknown kernel: nope",
      testTitle: "provisioner rejects unknown kernel names",
    },
    {
      run: () => {
        const m = manager();
        const k = m.startKernel("dynrt", undefined);
        const ok = m.getKernel(k.id).id === k.id && !okOf(() => m.getKernel("missing"));
        return `${ok}`;
      },
      expected: "true",
      testTitle: "get_kernel by id; missing id errors",
    },
    {
      run: () => {
        const m = manager();
        const k = m.startKernel("dynrt", undefined);
        const bus = m.connectChannels(k.id);
        bus.close(); // Rust: drop(bus)
        return `${m.getKernel(k.id).connections}`;
      },
      expected: "1",
      testTitle: "connect_channels increments the connection count",
    },
    {
      run: () => {
        const m = manager();
        const k = m.startKernel("dynrt", undefined);
        const bus = m.connectChannels(k.id);
        const ctx = testCtx("s1");
        // client sends an execute_request through the channel
        bus.send(executeRequestMsg("# hi", "c1"));
        const pending = m.pollInbox(k.id);
        const reply = m.dispatch(k.id, pending[0]!, ctx);
        // collect what the listener (bus.outgoing) received
        const states: string[] = [];
        while (bus.outgoing.length > 0) {
          states.push(bus.outgoing.shift()!.envelope.header.msgType);
        }
        const replyType = reply.reply?.envelope.header.msgType;
        return `${debugVec(states)}|${debugOption(replyType)}`;
      },
      expected: '["status", "stream", "status"]|Some("execute_reply")',
      testTitle: "execute flow: busy, stream output, idle broadcasts + execute_reply",
    },
    {
      run: () => {
        const m = manager();
        const k = m.startKernel("dynrt", undefined);
        const ctx = testCtx("s1");
        const reply = m.dispatch(k.id, kernelInfoRequestMsg(), ctx);
        const r = reply.reply!;
        return `${r.envelope.header.msgType}|${r.envelope.parentHeader !== null}`;
      },
      expected: "kernel_info_reply|true",
      testTitle: "kernel_info_request is auto-answered with parent header",
    },
    {
      run: () => {
        const m = manager();
        const k = m.startKernel("dynrt", undefined);
        m.interruptKernel(k.id);
        m.restartKernel(k.id);
        m.shutdownKernel(k.id);
        return `${!okOf(() => m.getKernel(k.id))}|${m.listKernels().length === 0}`;
      },
      expected: "true|true",
      testTitle: "interrupt/restart/shutdown lifecycle; shutdown removes the kernel",
    },
    {
      run: () => {
        const m = manager();
        return `${m.provisioner().listSpecs().length}`;
      },
      expected: "2",
      testTitle: "provisioner lists kernel specs",
    },
    {
      run: () => {
        const m = manager();
        const k = m.startKernel("dynrt", undefined);
        const ctx = testCtx("s1");
        const req = executeRequestMsg("# x", "c1");
        const reply = m.dispatch(k.id, req, ctx);
        const parentOk = reply.reply!.envelope.parentHeader?.msgId === req.envelope.header.msgId;
        return `${parentOk}|${MSG.EXECUTE_REPLY}`;
      },
      expected: "true|execute_reply",
      testTitle: "execute_reply carries the request as parent header",
    },
  ];
  const report = new TestReport("kernel_manager_cases", "jupyter-server adapters kernel_manager: DefaultKernelManager (src/adapters/server/kernel_manager.ts)");
  for (const testCase of testData) {
    report.beginCase(newTestTitle(testCase.testTitle));
    const got = testCase.run();
    if (got !== testCase.expected) {
      report.failCase(`expected ${JSON.stringify(testCase.expected)}, got ${JSON.stringify(got)}`);
    }
  }
  report.finish();
});

test("dispatch_by_name_cases", () => {
  const testData: KernelManagerCase[] = [
    {
      run: () => {
        const m = manager();
        const reply = m.dispatchByName("stub", executeRequestMsg("x", "c1"), testCtx("s"));
        const again = m.dispatchByName("stub", executeRequestMsg("y", "c2"), testCtx("s"));
        const kernels = m.listKernels();
        return `${reply.reply!.envelope.header.msgType}|${again.reply!.envelope.header.msgType}|${kernels.length}`;
      },
      expected: "execute_reply|execute_reply|1",
      testTitle: "dispatch_by_name starts the kernel once and reuses it (one running kernel)",
    },
    {
      run: () => {
        const m = manager();
        const first = m.kernelIdForName("stub");
        const second = m.kernelIdForName("stub");
        return `${first === second}|${m.listSpecs().length}`;
      },
      expected: "true|2",
      testTitle: "kernel_id_for_name is start-or-get; list_specs lists the provisioner's specs",
    },
    {
      run: () => {
        const m = manager();
        return errorMessageOf(() => m.dispatchByName("nope", executeRequestMsg("x", "c"), testCtx("s")));
      },
      expected: "unknown kernel: nope",
      testTitle: "dispatch_by_name on an unknown spec is an UnknownKernel error",
    },
    {
      run: () => {
        const m = manager();
        const first = m.kernelIdForName("stub");
        m.shutdownKernel(first);
        const second = m.kernelIdForName("stub");
        return `${first !== second}|${m.listKernels().length}`;
      },
      expected: "true|1",
      testTitle: "shutdown removes the by-name entry: next dispatch_by_name starts a fresh kernel",
    },
  ];
  const report = new TestReport("dispatch_by_name_cases", "jupyter-server adapters kernel_manager: start-or-get dispatch by spec name (src/adapters/server/kernel_manager.ts)");
  for (const testCase of testData) {
    report.beginCase(newTestTitle(testCase.testTitle));
    const got = testCase.run();
    if (got !== testCase.expected) {
      report.failCase(`expected ${JSON.stringify(testCase.expected)}, got ${JSON.stringify(got)}`);
    }
  }
  report.finish();
});
