# @dyn-rt/jupyter-client

What it means to **be a Jupyter client** (ADR 0019/0024): a `ClientTransport`
port (how the client reaches a server — sessions / contents / kernels /
channels, mirroring the jupyter server REST+WS surface) bundled into the
composite `Client` port (transport + client identity), with the high-level
operations (`openSession`, `kernelInfo`, `execute`) as composed functions.
The default adapters drive any `@dyn-rt/jupyter-server` `Server` in-process.
Port of `libs/rust/runtime/jupyter-client`.

**Async-first (ADR 0025):** every work method on the ports returns a
`Promise` (in TS interfaces that is the spelling of `async` — `async` is
implementation-only) so a local or remote transport shares one contract;
pure accessors (`session()`, `username()`, `listKernelSpecs()`) stay sync.
Call sites use prefix `await`.

Features:

- `ClientTransport` — the inner seam: `createSession`/`getSession`/`listSessions`/`updateSession`/`deleteSession`, `getContents`/`saveContents`/`createUntitled`/`renameContents`/`deleteContents`/`createCheckpoint`, `listKernelSpecs`/`startKernel`/`listKernels`/`interruptKernel`/`shutdownKernel`, and the channel ops `connect` / `send` / `dispatch` / `dispatchPending`
- composite `Client` = `ClientTransport` + `session()` / `username()` (the identity used to sign outgoing envelopes), with composed `clientOpenSession` / `clientKernelInfo` / `clientExecute` (`execute` = fresh channel + `execute_request` + dispatch inbox + collect iopub broadcasts into `ExecuteOutcome { reply, outputs }`)
- adapters: `LocalTransport<S extends Server = DefaultJupyterServer>` (delegates every op to the server's role ports; renamed from `LocalTransport` by ADR 0025) and `DefaultJupyterClient<T extends ClientTransport>` (transport + session + username)

Use cases:

- driving a notebook session end-to-end: open a session on a path, start the kernel from the notebook's kernelspec, `execute` each cell's markdown
- the composition roots (dyn-rt stack, validator/converter walkers) hold one client and swap only the transport
- a future WS/REST/ZMQ adapter implements `ClientTransport` once and becomes a full client

## Contents

- [@dyn-rt/jupyter-client](#dyn-rt-jupyter-client)
  - [Contents](#contents)
  - [`src/domain/client/ports.ts`](#srcdomainclientportsts)
  - [`src/adapters/client/local.ts`](#srcadaptersclientlocalts)
  - [`src/adapters/client/default_client.ts`](#srcadaptersclientdefault_clientts)
  - [`src/error.ts`](#srcerrorts)

## `src/domain/client/ports.ts`

### `ExecuteOutcome`, `ClientTransport` (port), `Client` (composite port)

- `ExecuteOutcome { reply: Message; outputs: Message[] }` — one `execute_request`'s shell reply plus the iopub broadcasts (status/outputs) in order
- `ClientTransport` — the server access (REST-ish ops + channel ops listed above)
- `Client extends ClientTransport` — adds `session()` / `username()`; the composed helpers are free functions: `clientCtx(client, sessionId)`, `clientOpenSession(client, path, kernelName?)`, `clientKernelInfo(client, kernelId)` (throws `ClientError` `NoReply` when no reply), `clientExecute(client, kernelId, code, cellId, sessionId)`

#### example(s)

```ts
import { DefaultJupyterClient, LocalTransport } from "@dyn-rt/jupyter-client";
import { DefaultJupyterServer } from "@dyn-rt/jupyter-server";
import type { KernelBackend, KernelProvisioner } from "@dyn-rt/jupyter-server";

const stubBackend: KernelBackend = {
  info: () => ({ protocolVersion: "5.4", implementation: "stub", languageInfo: { name: "markdown", version: "1", mimetype: "text/markdown", fileExtension: ".md" }, banner: "" }),
  handle: async () => ({ reply: undefined, broadcasts: [] }),
  interrupt: async () => {},
  shutdown: async () => {},
};
const provisioner: KernelProvisioner = { listSpecs: () => [], launch: async () => stubBackend };
const server = DefaultJupyterServer.new(provisioner);

const client = new DefaultJupyterClient(new LocalTransport(server), "client-session", "tester");
client.session(); // "client-session" (sync — pure accessor)

// work methods are async (ADR 0025) — await them:
const session = await client.openSession("demo.ipynb"); // POST /api/sessions (kernel from notebook metadata)
const kernel = await client.startKernel(session.kernel.name);
const info = await client.kernelInfo(kernel.id);
info.envelope.header.msgType; // "kernel_info_reply"

const outcome = await client.execute(kernel.id, "# hi\n", "cell-1", session.id);
outcome.reply.envelope.header.msgType; // "execute_reply"
outcome.outputs.map((m) => m.envelope.header.msgType); // ["status", …, "status"] — busy … idle
```

## `src/adapters/client/local.ts`

### `LocalTransport<S extends Server = DefaultJupyterServer>`

The local (same-process) `ClientTransport`: `new(server)` + `server()` getter; every
operation is a role-port call on the server, so a custom `Server`
implementation is driven exactly like the default one. `dispatchPending`
= `pollInbox` + dispatch each, keeping the last reply; `ClientError`s wrap
server/protocol failures (`server error: …`, `protocol error: …`).

## `src/adapters/client/default_client.ts`

### `DefaultJupyterClient<T extends ClientTransport>`

The composed default client: `new DefaultJupyterClient(transport, session, username)`
(Rust argument order: transport first), `transport()` getter, identity
`session()` / `username()`, and the full transport surface plus thin
wrappers for the composed ops (`openSession`, `kernelInfo`, `execute`).

#### example(s)

```ts
import { DefaultJupyterClient, LocalTransport } from "@dyn-rt/jupyter-client";
import { DefaultJupyterServer } from "@dyn-rt/jupyter-server";
import type { KernelBackend, KernelProvisioner } from "@dyn-rt/jupyter-server";

const stubBackend: KernelBackend = {
  info: () => ({ protocolVersion: "5.4", implementation: "stub", languageInfo: { name: "markdown", version: "1", mimetype: "text/markdown", fileExtension: ".md" }, banner: "" }),
  handle: async () => ({ reply: undefined, broadcasts: [] }),
  interrupt: async () => {},
  shutdown: async () => {},
};
const stubProvisioner: KernelProvisioner = { listSpecs: () => [], launch: () => stubBackend };
const server = DefaultJupyterServer.new(stubProvisioner);
const client = new DefaultJupyterClient(new LocalTransport(server), "s-1", "tester");

// contents through the client:
const untitled = await client.createUntitled("", ".ipynb", "notebook");
await client.saveContents("demo.ipynb", untitled);
(await client.getContents("demo.ipynb", true)).path; // "demo.ipynb"

// sessions + kernels:
client.listKernelSpecs().map((s) => s.name); // ["dynrt", …] (sync — static metadata)
const session = await client.openSession("demo.ipynb");
(await client.listSessions()).length; // 1
await client.deleteSession(session.id);
```

## `src/error.ts`

`ClientError` — closed vocabulary (class with `kind`): `Server`, `Protocol`,
`NoReply` (carries `msgType`), `Adapter` — Display messages verbatim
(`server error: …`, `protocol error: …`, `no reply for execute_reply`,
`client adapter failed: …`).

#### example(s)

```ts
import { ClientError, DefaultJupyterClient, LocalTransport } from "@dyn-rt/jupyter-client";
import { DefaultJupyterServer } from "@dyn-rt/jupyter-server";
import type { KernelBackend, KernelProvisioner } from "@dyn-rt/jupyter-server";

const stubBackend: KernelBackend = {
  info: () => ({ protocolVersion: "5.4", implementation: "stub", languageInfo: { name: "markdown", version: "1", mimetype: "text/markdown", fileExtension: ".md" }, banner: "" }),
  handle: async () => ({ reply: undefined, broadcasts: [] }),
  interrupt: async () => {},
  shutdown: async () => {},
};
const stubProvisioner: KernelProvisioner = { listSpecs: () => [], launch: () => stubBackend };
const client = new DefaultJupyterClient(new LocalTransport(DefaultJupyterServer.new(stubProvisioner)), "s-1", "tester");
try {
  client.kernelInfo("no-such-kernel");
} catch (err) {
  (err as ClientError).kind; // "Server" (wrapping the server's not-found)
}
```

---

Part of [dyn-rt](https://github.com/rogonion/dyn-rt). License: MIT (see LICENSE).
