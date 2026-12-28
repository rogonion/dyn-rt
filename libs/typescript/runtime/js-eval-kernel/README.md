# @dyn-rt/js-eval-kernel

The **js-eval endpoint kernel** (ADR 0022 — it executes, it never routes):
a `KernelBackend` that evaluates plain JavaScript with a plain `eval()` in the
current program context. A code cell carries a fenced block tagged
`dynrt://js-eval/run` with a `js` / `javascript` / `mjs` format token; the
fenced body **is** the script. The completion value comes back as an iopub
`execute_result` (text/plain + application/json), a thrown error as an `error`
broadcast + `status: "error"` reply.

> Full-trust, not a sandbox: the script runs with the full process access of the
> host program (no `node:vm`, no isolation). Only run notebooks you trust.

Features:

- directive: `dynrt://js-eval/run`, formats `js` / `javascript` / `mjs` (body = raw JS source)
- plain **indirect** `eval` (`const globalEval = eval; globalEval(code)`) — global scope of the current program, so `var` / function declarations / global lexical bindings **persist across cells** (REPL-like)
- ports (ADR 0024): `ScriptEvaluator` (`evalScript(code) -> Promise<unknown>` — the override seam, async-first per ADR 0025 since JS eval can genuinely be async; default `PlainEvalScriptEvaluator`) bundled with `KernelBackend` in the composite `JsEvalKernel`; the execute flow is `executeCell(kernel, request, ctx, executionCount) -> Promise<KernelReply>`
- typed directive builders: `runUri()`, `EvalPayload` (`run(source)`, `toDirective`/`toFence`/`fromDirective`/`fromCell`), `EvalCell`
- `DefaultJsEvalKernel`, `JsEvalKernelProvisioner` (spec `js-eval`, pattern `dynrt://js-eval/**`), `registerOn(router, evaluator?)` to wire it onto the md-uri-router-kernel's provisioner
- fixtures: `libs/testdata/js-eval-kernel/*.ipynb` (TS-only consumers — Rust has no eval kernel)

Use cases:

- scripting cells in a notebook session: quick computations, state kept across cells, glue code between fn-kernel invocations
- the router (`dynrt` spec) forwards `dynrt://js-eval/**` cells here exactly like any other endpoint kernel

## Contents

- [@dyn-rt/js-eval-kernel](#dyn-rt-js-eval-kernel)
  - [Contents](#contents)
  - [`src/domain/eval.ts`](#srcdomainevalts)
  - [`src/domain/kernel.ts`](#srcdomainkernelts)
  - [`src/adapters/evaluator.ts`](#srcadaptersevaluatorts)
  - [`src/adapters/directives.ts`](#srcadaptersdirectivests)
  - [`src/adapters/kernel/default.ts` + `mod.ts`](#srcadapterskerneldefaultts--modts)
  - [`src/error.ts`](#srcerrorts)

## `src/domain/eval.ts`

### Constants, `opPath` / `isRunPath` / `ourDirectives`, `executeResultMsg` / `errorMsg`

- `KERNEL_AUTHORITY = "js-eval"`, `RUN_URI = "dynrt://js-eval/run"`, `RUN_PATH = "run"`, `SPEC_FORMATS = ["js", "javascript", "mjs"]`
- `opPath(directive)` — the path after the authority; `isRunPath` — the run op; `ourDirectives(set)` — the cell's directives addressed to us
- `executeResultMsg(request, count, value)` — iopub `execute_result`: `data["text/plain"] = stableString(value)`, plus `data["application/json"]` when `JSON.stringify(value)` is defined
- `errorMsg(request, err)` — iopub `error`: `ename: "JsEvalError"`, `evalue` = message, `traceback` = [raw stack]

## `src/domain/kernel.ts`

### `ScriptEvaluator` (port), `JsEvalKernel` (composite port), `executeCell`

- `ScriptEvaluator { evalScript(code: string): unknown }` — the one seam; the default is plain eval, a restricted implementation could replace it without touching the kernel
- `JsEvalKernel extends KernelBackend { evaluator(): ScriptEvaluator }`
- `executeCell(kernel, request, ctx, executionCount) -> Promise<KernelReply>` (async — ADR 0025) — parse the `execute_request`, extract directives, eval each `dynrt://js-eval/run` body, broadcast the completion value (unless `silent`), first failure broadcasts the error and stops; no directive → `NoDirective` error; reply is `execute_reply { status, execution_count, user_expressions: {} }` on shell

#### example(s)

````ts
import { DefaultJsEvalKernel, executeCell } from "@dyn-rt/js-eval-kernel";
import { executeRequest } from "@dyn-rt/jupyter-protocol";

const kernel = DefaultJsEvalKernel.new();
const cell = (src: string) => executeRequest("```js dynrt://js-eval/run\n" + src + "\n```\n", "cell-1", "s-1", "me");

const r1 = await executeCell(kernel, cell("var c = (globalThis.c ?? 0) + 21; c"), { sessionId: "s-1" }, 1);
r1.reply!.envelope.content as Record<string, unknown>; // { status: "ok", execution_count: 1, user_expressions: {} }
(r1.broadcasts[0]!.envelope.content as any).data; // { "text/plain": "21", "application/json": "21" }

// global state persists across cells (indirect eval, global scope):
const r2 = await executeCell(kernel, cell("globalThis.c + 21"), { sessionId: "s-1" }, 2);
(r2.broadcasts[0]!.envelope.content as any).data["text/plain"]; // "42"
````

## `src/adapters/evaluator.ts`

### `PlainEvalScriptEvaluator`

`async evalScript(code)` = `const globalEval = eval; return globalEval(code)` — plain indirect eval in the current program's global scope. No `node:vm`, no sandbox; global bindings persist across calls.

## `src/adapters/directives.ts`

### `runUri()`, `isSpecFormat()`, `EvalPayload`, `EvalCell`

Typed builders instead of raw strings: `EvalPayload.run(source)` → `toFence("js")` renders the ```js dynrt://js-eval/run fence; `EvalPayload.fromCell(cellMarkdown)` parses it back. `EvalCell` composes a whole cell (`run(source, format)`, `directive(d)`, `toMarkdown()`).

#### example(s)

````ts
import { EvalPayload, EvalCell } from "@dyn-rt/js-eval-kernel";

const fence = EvalPayload.run("21 * 2").toFence("js");
// ```js dynrt://js-eval/run
// 21 * 2
// ```
EvalPayload.fromCell(fence)!.source; // "21 * 2"

const cell = EvalCell.new().run("1 + 1", "mjs").run("2 * 2", "javascript");
cell.toMarkdown(); // two fences
cell.len(); // 2
````

## `src/adapters/kernel/default.ts` + `mod.ts`

### `DefaultJsEvalKernel`

`DefaultJsEvalKernel.new(evaluator?)` (default `PlainEvalScriptEvaluator`); `evaluatorHandle()`, `executionCount()` / `interrupted()` / `shutdowns()`; `info()` reports protocol 5.4, implementation `js-eval-kernel`, language typescript; `handle` runs `executeCell`.

### `JsEvalKernelProvisioner`, `registerOn`

`JsEvalKernelProvisioner` serves the `js-eval` kernelspec (pattern `dynrt://js-eval/**`, formats js/javascript/mjs); `registerOn(routerProvisioner, evaluator?)` registers it on e.g. the md-uri-router-kernel's provisioner so the `dynrt` router routes these cells here.

#### example(s)

````ts
import { DefaultJsEvalKernel, JsEvalKernelProvisioner, registerOn } from "@dyn-rt/js-eval-kernel";
import { composeLocalServer, MdUriRouterKernelProvisioner } from "@dyn-rt/md-uri-router-kernel";
import { DefaultJupyterClient, LocalTransport, clientExecute } from "@dyn-rt/jupyter-client";

const provisioner = MdUriRouterKernelProvisioner.new();
registerOn(provisioner);
const server = composeLocalServer(provisioner);
const client = new DefaultJupyterClient(new LocalTransport(server), "s-1", "tester");

const kernel = await client.startKernel("dynrt");
const out = await clientExecute(client, kernel.id, "```js dynrt://js-eval/run\n21 * 2\n```\n", "cell-1", "s-1");
(out.reply.envelope.content as any).status; // "ok" — routed dynrt -> js-eval
(out.outputs[0]!.envelope.content as any).data["text/plain"]; // "42"
````

## `src/error.ts`

`JsEvalKernelError` — closed vocabulary (class with `kind`): `Eval` (script threw; carries `cause`), `NoDirective` (cell has no `dynrt://js-eval/*` directive), `Payload`, `Adapter`.

---

Part of [dyn-rt](https://github.com/rogonion/dyn-rt). License: MIT (see LICENSE).
