# @dyn-rt/jupyter-protocol

The Jupyter substrate for dyn-rt (ADR 0018), in two halves: the **nbformat v4**
notebook document as a pure-JSON tree (`Notebook` over `Record<string, unknown>`
with well-known-key accessors + the `NotebookCodec` port), and the **Jupyter
Messaging Protocol 5.4** wire types (`Channel`, `Header`, `Envelope`, `Message`,
the `MSG` vocabulary, the `execute_request` content view, the `EnvelopeSigner`
port). In TS the reflect tree collapses to native JSON, so envelopes carry
`content: unknown` and notebooks are plain objects. Port of
`libs/rust/runtime/jupyter-protocol`.

Features:

- nbformat v4: `Notebook` with `nbformat` / `nbformatMinor` / `metadata` / `cells` / `cellCount` / `cell(i)` accessors, the `nb` well-known-key constants, `validateNotebook` (full structural validation, verbatim error messages shared with Rust), and the `JsonNotebookCodec` adapter (native `JSON.parse` / pretty `JSON.stringify`)
- wire protocol 5.4: the five `Channel`s, `Header` / `Envelope` / `Message`, the 24-entry `MSG` type vocabulary, `EXEC` content keys, `ExecuteRequest` (a kernel receives only code + cell_id + flags), `EnvelopeSigner` port with the default `UnsignedSigner`
- application: `newMsgId`, `systemDateIso8601`, `newHeader`, `replyEnvelope`, `executeRequest` / `kernelInfoRequest` builders, `parseExecuteRequest`
- conformance: shared `.ipynb` fixtures in `libs/testdata/nbformat/` (minimal, kitchen-sink) are parsed, validated, and re-serialized by the test suite

Use cases:

- the document model the jupyter-server's ContentsService stores and hands out
- the envelope every kernel request/reply travels in (md-uri-router-kernel stamps ride in `metadata`/content, never in protocol fields)
- any dyn-rt kernel's input: `parseExecuteRequest` gives code + cell_id + flags — nothing else reaches a kernel

## Contents

- [@dyn-rt/jupyter-protocol](#dyn-rt-jupyter-protocol)
  - [Contents](#contents)
  - [`src/domain/nbformat.ts`](#srcdomainnbformachts)
  - [`src/domain/server.ts`](#srcdomainserverts)
  - [`src/application/nbformat.ts`](#srcapplicationnbformachts)
  - [`src/application/server.ts`](#srcapplicationserverts)
  - [`src/adapters/nbformat/json.ts`](#srcadaptersnbformatjsonts)
  - [`src/error.ts`](#srcerrorts)
  - [`src/index.ts`](#srcindexts)

## `src/domain/nbformat.ts`

The nbformat v4 document as a pure-JSON tree.

### `nb`, `EntityMap`, `JsonSeq`, `Notebook`, `NotebookCodec` (port)

- `nb` — the well-known key constants (`CELLS`, `METADATA`, `NBFORMAT`, `NBFORMAT_MINOR`, `CELL_ID`, `CELL_TYPE`, `SOURCE`, `OUTPUTS`, `EXECUTION_COUNT`, `CODE`, `MARKDOWN`, `RAW`)
- `EntityMap = Record<string, unknown>`; `JsonSeq = unknown[]` (in TS, JSON arrays clone natively — the Rust `JsonSeq` exists only because `Vec<Box<dyn Reflect>>` cannot element-wise clone)
- `Notebook` — wraps the root map: `fromMap`, `map()`, `intoMap()`, `nbformat()`, `nbformatMinor()`, `metadata()`, `cells()`, `cellCount()`, `cell(index)`
- `NotebookCodec` — the port: `fromJson(text) -> Notebook`, `toJson(notebook) -> string`

#### example(s)

```ts
import { Notebook, nb, JsonNotebookCodec, validateNotebook } from "@dyn-rt/jupyter-protocol";
import { readTestdata } from "@dyn-rt/test-support";

const codec = new JsonNotebookCodec();
const notebook = codec.fromJson(readTestdata("nbformat", "minimal.ipynb"));
validateNotebook(notebook); // throws JupyterProtocolError InvalidNotebook when invalid
notebook.nbformat(); // 4
notebook.cellCount(); // 1
notebook.cell(0)![nb.CELL_TYPE]; // "code"
codec.toJson(notebook).startsWith("{"); // true — pretty-printed JSON
```

## `src/domain/server.ts`

The wire protocol 5.4 types.

### `PROTOCOL_VERSION`, `Channel`, `Header`, `Envelope`, `Message`, `MSG`, `EXEC`, `ExecuteRequest`, `EnvelopeSigner` (port)

- `Channel` — `"shell" | "iopub" | "stdin" | "control" | "heartbeat"` with `CHANNEL_ALL` in wire order and `channelAsStr`
- `Header` — `{ msgId, session, username, date, msgType, version }`
- `Envelope` — `{ header, parentHeader: Header | null, metadata: EntityMap, content: unknown, buffers: Uint8Array[] }` (absent = `null`, JSON-native)
- `Message` — `{ envelope, channel }`
- `MSG` — the 24-entry msg_type vocabulary; `EXEC` — the `execute_request` content keys
- `ExecuteRequest` — the kernel's complete input: `code`, `cellId: string | null`, `silent`, `storeHistory`, `userExpressions`, `allowStdin`, `stopOnError`
- `EnvelopeSigner` — the port: `signature(parts)` / `verify(parts, signature)`

#### example(s)

```ts
import { Channel, CHANNEL_ALL, channelAsStr, MSG, EXEC } from "@dyn-rt/jupyter-protocol";

CHANNEL_ALL; // ["shell", "iopub", "stdin", "control", "heartbeat"]
channelAsStr(Channel.Shell); // "shell"
MSG.EXECUTE_REQUEST; // "execute_request"
EXEC.CODE; // "code"
```

## `src/application/nbformat.ts`

### `validateNotebook`

Full nbformat v4 structural validation: `nbformat == 4`, `nbformat_minor` in
0..=5, `cells` a sequence of maps with `cell_type` in code/markdown/raw, every
cell with an `id` string and a `metadata` map, code cells additionally with
`outputs` sequence and `execution_count`. Throws `JupyterProtocolError`
(kind `InvalidNotebook`) with messages byte-identical to the Rust crate.

#### example(s)

```ts
import { Notebook, validateNotebook, JupyterProtocolError } from "@dyn-rt/jupyter-protocol";

validateNotebook(Notebook.fromMap({ nbformat: 3, nbformat_minor: 5, cells: [] }));
// throws: invalid notebook document: "nbformat" must be 4, got Some(3)
```

## `src/application/server.ts`

Message construction and parsing.

### `newMsgId` / `systemDateIso8601` / `newHeader` / `replyEnvelope`

- `newMsgId()` — `msg-<16 hex digits>` from a module counter (uniqueness is the only contract)
- `systemDateIso8601()` — current UTC time as `YYYY-MM-DDTHH:MM:SSZ` (explicit civil-from-days conversion, no date library)
- `newHeader(msgType, session, username)` — fresh request header (version `5.4`)
- `replyEnvelope(parent, msgType, content)` — reply envelope: same session, `parentHeader` set, fresh id, empty metadata/buffers

### `executeRequest` / `kernelInfoRequest` / `parseExecuteRequest` / `UnsignedSigner`

- `executeRequest(code, cellId, session, username)` — the shell `execute_request` message (defaults: silent=false, store_history=true, allow_stdin=true, stop_on_error=true, user_expressions={})
- `kernelInfoRequest(session, username)` — the shell `kernel_info_request` message
- `parseExecuteRequest(content)` — content map → `ExecuteRequest` (protocol defaults applied; missing `code` throws `InvalidEnvelope`)
- `UnsignedSigner` — the default in-process `EnvelopeSigner` (empty signature, verify always true)

#### example(s)

```ts
import { executeRequest, parseExecuteRequest, UnsignedSigner, MSG } from "@dyn-rt/jupyter-protocol";

const msg = executeRequest("# hi\n", "cell-1", "session-1", "declan");
msg.channel; // "shell"
msg.envelope.header.msgType; // "execute_request"
const req = parseExecuteRequest(msg.envelope.content as Record<string, unknown>);
req.code; // "# hi\n"
req.cellId; // "cell-1"
req.storeHistory; // true — protocol default

new UnsignedSigner().verify([], ""); // true
```

## `src/adapters/nbformat/json.ts`

### `JsonNotebookCodec`

The `NotebookCodec` adapter over native JSON: `fromJson` = `JSON.parse` (root
must be a plain object) and `toJson` = pretty `JSON.stringify(_, null, 2)` —
the TS analogue of the Rust `serde_json` adapter. Only JSON-representable
shapes cross the boundary (maps, arrays, strings, numbers, bools, null).

#### example(s)

```ts
import { JsonNotebookCodec, validateNotebook } from "@dyn-rt/jupyter-protocol";
import { readTestdata } from "@dyn-rt/test-support";

const codec = new JsonNotebookCodec();
for (const f of ["minimal.ipynb", "kitchen-sink.ipynb"]) {
  const nb = codec.fromJson(readTestdata("nbformat", f));
  validateNotebook(nb); // ok
  codec.fromJson(codec.toJson(nb)).cellCount(); // === nb.cellCount()
}
```

## `src/error.ts`

`JupyterProtocolError` — the module's closed error vocabulary (class with a
`kind` discriminant): `Codec`, `InvalidNotebook`, `InvalidEnvelope`,
`UnknownMessageType`, `Adapter`.

#### example(s)

```ts
import { JsonNotebookCodec, JupyterProtocolError } from "@dyn-rt/jupyter-protocol";

try {
  new JsonNotebookCodec().fromJson("[1, 2]");
} catch (err) {
  (err as JupyterProtocolError).kind; // "Codec"
  (err as JupyterProtocolError).message; // "jupyter codec failed: notebook JSON root is not an object"
}
```

## `src/index.ts`

The public surface: `domain` / `application` / `adapters` namespaces + flat
re-exports of domain and application and error, plus the `JsonNotebookCodec`
named export.

---

Part of [dyn-rt](https://github.com/rogonion/dyn-rt). License: MIT (see LICENSE).
