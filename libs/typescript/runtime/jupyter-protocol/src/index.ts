// dyn-rt jupyter-protocol module (ADR 0018), port of
// libs/rust/runtime/jupyter-protocol: the Jupyter wire protocol as the
// runtime substrate, blind to dyn-rt markdown directives (those are
// interpreted later by the jupyter-server md-router-kernel over
// @dyn-rt/md-directive).
//
// Each layer is split by subdomain — `{domain|application|adapters}/{nbformat|server}`:
//
// - `domain/nbformat.ts` — the nbformat v4 [`Notebook`] as a pure-JSON tree
//   (+ [`JsonSeq`]) and the [`NotebookCodec`] port.
// - `domain/server.ts` — wire types: [`Channel`], [`Header`], [`Envelope`],
//   [`Message`], the [`MSG`] vocabulary, [`ExecuteRequest`] (code + `cell_id`
//   + flags only), and the [`EnvelopeSigner`] port.
// - `application/nbformat.ts` — `validateNotebook`.
// - `application/server.ts` — `execute_request` parsing, envelope
//   construction/reply helpers, the default unsigned signer.
// - `adapters/nbformat/json.ts` — the notebook JSON codec
//   ([`JsonNotebookCodec`]). The domain never names a JSON library.
// - `error.ts` — [`JupyterProtocolError`].

import * as domain from "./domain/index.ts";
import * as application from "./application/index.ts";
import * as adapters from "./adapters/index.ts";

export { domain, application, adapters };
export * from "./domain/index.ts";
export * from "./application/index.ts";
export * from "./error.ts";
export { JsonNotebookCodec } from "./adapters/nbformat/json.ts";
