# @dyn-rt/jupyter-server

What it means to **be a Jupyter server** (ADR 0019/0024): five role ports —
`ContentsService`, `KernelManager`, `SessionManager`, `KernelProvisioner`,
`KernelBackend` — bundled into one composite `Server` interface, with the
in-process `Default*` adapters wired together as `DefaultJupyterServer`.
Modeled on the jupyter server REST/WS surface (`/api/contents/*`,
`/api/sessions`, `/api/kernels`, `/api/kernelspecs`, WS channels), in-process.
**Async-first (ADR 0025):** every work method on the role ports returns a
`Promise` (in TS interfaces that is the spelling of `async`), so a ZMQ/WS or
remote adapter implements the same ports later without touching the domain;
pure accessors (`info()`, `listSpecs()`, `provisioner()`) stay sync. Locally
the promises resolve immediately. Port of `libs/rust/runtime/jupyter-server`.

Features:

- domain models mirroring the `/api/*` resources: `KernelSpec`, `KernelModel`, `KernelInfo`/`LanguageInfo`, `SessionModel`, `CreateSessionRequest`, `PatchSessionRequest`, `ContentModel` with `Content = { Notebook } | { Text } | { Directory }`, `Checkpoint`
- the five role ports (interfaces) + composite `Server` (extends all five) with composed operations `serverOpenNotebookSession` / `serverHandle` / `serverConnect`
- `KernelBackend` — what a running kernel's execution engine is: `info()` (sync), `handle(request, ctx) -> Promise<KernelReply>`, `interrupt() -> Promise<void>`, `shutdown(restart) -> Promise<void>` (async — ADR 0025)
- `KernelManager.dispatch` wraps execution in busy/idle iopub status broadcasts, fans broadcasts out to channel listeners, and returns the shell/control reply; `kernelIdForName`/`dispatchByName` are the server-side half of middleware-kernel proxying (a downstream kernel is a normal server kernel; the stamp chain is the loop guard)
- adapters: `InMemoryContentsService` (dumb notebook/text store, never interprets cells), `DefaultKernelManager`, `DefaultSessionManager`, `DefaultJupyterServer` (generic over the contents + kernel-manager ports via `withParts`)
- `KernelChannelBus` — the client↔kernel channel ends as in-memory queues (`incoming` shared inbox, `outgoing` per-connection broadcast queue)

Use cases:

- the server every dyn-rt kernel runs on: the md-uri-router-kernel proxies by `dispatchByName` to downstream kernels registered in the provisioner
- the ContentsService is the store the jupyter-client reads/writes `.ipynb` documents through
- tests drive it with a stub `KernelBackend`/`KernelProvisioner`; production wires the real kernels

## Contents

- [@dyn-rt/jupyter-server](#dyn-rt-jupyter-server)
  - [Contents](#contents)
  - [`src/domain/server/models.ts`](#srcdomainservermodelsts)
  - [`src/domain/server/ports.ts`](#srcdomainserverportsts)
  - [`src/adapters/server/contents.ts`](#srcadaptersservercontentsts)
  - [`src/adapters/server/kernel_manager.ts` + `dispatch.ts`](#srcadaptersserverkernel_managerts--dispatchts)
  - [`src/adapters/server/sessions.ts`](#srcadaptersserversessionsts)
  - [`src/adapters/server/default_server.ts`](#srcadaptersserverdefault_serverts)
  - [`src/error.ts`](#srcerrorts)

## `src/domain/server/models.ts`

The REST/WS model shapes as plain interfaces; `Content` is a tagged union.
Notebooks inside `ContentModel` are opaque `Notebook` trees from
`@dyn-rt/jupyter-protocol`.

#### example(s)

```ts
import type { Content, ContentModel, KernelModel } from "@dyn-rt/jupyter-server";

const model: ContentModel = {
  path: "notebooks/demo.ipynb",
  content: { Text: "not a notebook" },
  created: "2026-01-01T00:00:00Z",
  lastModified: "2026-01-01T00:00:00Z",
};
"Text" in model.content; // true
```

## `src/domain/server/ports.ts`

The role ports and the composite.

### `ExecutionContext`, `KernelReply`, `KernelChannelBus`

- `ExecutionContext { sessionId, notebookMetadata?, cellMetadata? }` — per-session context handed to kernels (the dyn-rt core never requires the metadata; the code string is the carrier)
- `KernelReply { reply: Message | undefined; broadcasts: Message[] }` — what a kernel produces for one request
- `KernelChannelBus` — class with `incoming: Message[]` (shared kernel inbox; `send()` lands where `pollInbox` drains) and `outgoing: Message[]` (per-connection broadcast queue)

### `KernelBackend` (port)

A running kernel's execution engine: `info() -> KernelInfo` (sync — pure
metadata), `handle(request, ctx) -> Promise<KernelReply>`, `interrupt() ->
Promise<void>`, `shutdown(restart) -> Promise<void>` (async — ADR 0025).
One impl per kernel (the md-uri-router-kernel, fn-kernel, …).

### `KernelProvisioner` (port)

`listSpecs() -> KernelSpec[]` (sync), `launch(kernelName, notebookMetadata?) -> Promise<KernelBackend>` (async — ADR 0025) — backs `/api/kernelspecs` and `POST /api/kernels`.

### `ContentsService` (port)

`get(path, content)`, `save`, `createUntitled`, `rename`, `delete`,
`createCheckpoint`, `restoreCheckpoint` — all `Promise`-returning (async —
ADR 0025); the dumb store of notebook/file content; it never interprets cells.

### `SessionManager` (port)

`createOrGet(req)`, `getSession(id)`, `list()`, `update(id, patch)`,
`deleteSession(id)` — all `Promise`-returning (ADR 0025). Creating a session fetches the notebook via the contents
service, extracts its metadata, and starts the kernel via the kernel manager.

### `KernelManager` (port)

`startKernel`, `getKernel`, `listKernels`, `interruptKernel`, `restartKernel`,
`shutdownKernel`, `connectChannels(id) -> Promise<KernelChannelBus>`,
`dispatch(kernelId, msg, ctx) -> Promise<KernelReply>` (busy/idle wrapping +
broadcast fan-out + reply) — all async (ADR 0025), `provisioner()` (sync),
`sendRequest` / `pollInbox` (the in-process loop, async), plus composed
`kernelIdForName(name)` / `dispatchByName(name, request, ctx) -> Promise<KernelReply>`.

### `Server` (composite port, ADR 0024)

`interface Server extends KernelProvisioner, KernelManager, SessionManager, ContentsService` —
one object is a full server; the role ports remain separately implementable.
Composed helpers: `serverOpenNotebookSession(server, path, kernelName?)`
(pulls the notebook from contents for its metadata, then create-or-get the
session), `serverHandle`, `serverConnect`.

#### example(s)

```ts
import { DefaultJupyterServer, serverOpenNotebookSession } from "@dyn-rt/jupyter-server";
import type { KernelBackend, KernelProvisioner, KernelSpec } from "@dyn-rt/jupyter-server";
import { executeRequest } from "@dyn-rt/jupyter-protocol";

// a stub kernel backend + a provisioner that knows one kernel spec
const stubBackend: KernelBackend = {
  info: () => ({ protocolVersion: "5.4", implementation: "stub", languageInfo: { name: "markdown", version: "1", mimetype: "text/markdown", fileExtension: ".md" }, banner: "" }),
  handle: () => ({ reply: undefined, broadcasts: [] }),
  interrupt: () => {},
  shutdown: () => {},
};
const provisioner: KernelProvisioner = {
  listSpecs: (): KernelSpec[] => [{ name: "dynrt", displayName: "dyn-rt", language: "markdown", metadata: {} }],
  launch: (name: string): KernelBackend => {
    if (name !== "dynrt") throw new Error("unknown kernel: " + name);
    return stubBackend;
  },
};
const server = DefaultJupyterServer.new(provisioner);

// POST /api/sessions flow: contents -> metadata -> session
const session = serverOpenNotebookSession(server, "demo.ipynb");
session.kernel.name; // "dynrt"

// WS flow: connect a channel, send a request, dispatch the inbox
const bus = server.connectChannels(session.kernel.id);
server.sendRequest(session.kernel.id, executeRequest("# hi\n", "cell-1", "s-1", "me"));
const pending = server.pollInbox(session.kernel.id); // 1 request drained
```

## `src/adapters/server/contents.ts`

### `InMemoryContentsService`

The default `ContentsService`: an in-memory path → `ContentModel` store.
Notebooks are parsed via `JsonNotebookCodec` and validated with
`validateNotebook` on save; `createUntitled` makes an empty notebook or text
file; checkpoints snapshot the content. Helpers: `emptyNotebook()`,
`cloneContent`, `cloneContentModel`.

#### example(s)

```ts
import { InMemoryContentsService } from "@dyn-rt/jupyter-server";

const contents = new InMemoryContentsService();
const model = await contents.createUntitled("", ".ipynb", "notebook");
await contents.save("a.ipynb", model);
(await contents.get("a.ipynb", true)).content; // { Notebook: … }
await contents.createCheckpoint("a.ipynb"); // { id: "1", lastModified: … }
```

## `src/adapters/server/kernel_manager.ts` + `dispatch.ts`

### `DefaultKernelManager`

The default `KernelManager`: holds the provisioner and the running kernels
(`id -> { model, backend, inbox, buses }`). `dispatch` checks the kernel out
of the registry while the backend runs (re-inserting in a `finally`) so a
re-entrant proxy hop starts a fresh instance — the stamp chain is the loop
guard. `dispatch.ts` has the message builders: `statusMessage`,
`kernelInfoReply`, `shellReply`, `executeRequestOf`.

## `src/adapters/server/sessions.ts`

### `DefaultSessionManager`

The default `SessionManager`: binds notebook path + kernel name (default
`"dynrt"`) to a running kernel model; create-or-get semantics.

## `src/adapters/server/default_server.ts`

### `DefaultJupyterServer<C, K>`

The composed in-process server implementing the composite `Server` port by
delegating to its parts. `DefaultJupyterServer.new(provisioner)` is the
all-default composition; `DefaultJupyterServer.withParts(contents, kernels)`
swaps any sub-port (e.g. a disk-backed contents service). `handleMessage` /
`connect` are the composed WS-flow entry points.

#### example(s)

```ts
import { DefaultJupyterServer } from "@dyn-rt/jupyter-server";
import type { KernelBackend, KernelProvisioner } from "@dyn-rt/jupyter-server";
import { executeRequest } from "@dyn-rt/jupyter-protocol";

const stubBackend: KernelBackend = {
  info: () => ({ protocolVersion: "5.4", implementation: "stub", languageInfo: { name: "markdown", version: "1", mimetype: "text/markdown", fileExtension: ".md" }, banner: "" }),
  handle: async () => ({ reply: undefined, broadcasts: [] }),
  interrupt: async () => {},
  shutdown: async () => {},
};
const provisioner: KernelProvisioner = { listSpecs: () => [], launch: async () => stubBackend };
const server = DefaultJupyterServer.new(provisioner);
const kernel = await server.startKernel("dynrt");
const reply = await server.handleMessage(kernel.id, executeRequest("# hi\n", "cell-1", "s-1", "me"), { sessionId: "s-1", notebookMetadata: undefined, cellMetadata: undefined });
reply.broadcasts.map((b) => b.envelope.header.msgType); // ["status", …, "status"] — busy … idle
reply.reply!.envelope.header.msgType; // "execute_reply"
```

## `src/error.ts`

`ServerError` — closed vocabulary (class with `kind`): `UnknownKernel`,
`NotFound`, `Contents`, `Kernel`, `InvalidRequest`, `Adapter` — Display
messages verbatim from Rust.

---

Part of [dyn-rt](https://github.com/rogonion/dyn-rt). License: MIT (see LICENSE).
