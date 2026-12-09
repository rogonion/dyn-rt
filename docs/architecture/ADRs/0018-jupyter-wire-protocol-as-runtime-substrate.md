# ADR 0018 — The Jupyter wire protocol is the runtime substrate; code cells carry the dyn-rt metadata

## Status

Accepted (being implemented in `libs/rust/runtime/`, Rust 2.x line, branch `jupyter-server`).
The "md-router-kernel" named in decision 4 is now `md-uri-router-kernel` — see
ADR 0021 (directive syntax) and ADR 0022 (kernel chain) for the current shape.

## Context

The earlier notebook-runtime line (ADR 0011–0014) extended the **nbformat** with
dyn-rt metadata on cells/references, which forced the custom locator / kernel
dispatcher / contents-routing machinery and made it hard for a vanilla client
(VS Code, JupyterLab) to participate, because the metadata had to travel in
nbformat fields the protocol does not forward to a kernel. The
jupyter-notebook-runtime pivot that extended nbformat is iceboxed
(`icebox/jupyter-notebook-runtime`); the `.tmp/jupyter-server-*-spec.*` documents
sketch a trait-driven server over the real protocol.

The real Jupyter Messaging Protocol already solves the transport and metadata
problem differently: a notebook binds to ONE kernel via `metadata.kernelspec`
(one kernel per session, never per cell); only `code` cells are sent to the
kernel, and since protocol **5.4** an `execute_request` carries exactly
`code`, `cell_id` (standardized UUID string of the cell), and the execution
flags (`silent`, `store_history`, `allow_stdin`, `stop_on_error`,
`user_expressions`). A notebook whose kernel language is `markdown`/`dynrt`
therefore sends **markdown text** as the code — a vanilla client passes it
verbatim with no metadata-passing issue. The code itself is the metadata.

## Decision

1. **Protocol baseline 5.4, implemented as pure domain types** in
   `libs/rust/runtime/jupyter-protocol` (`dyn-rt-jupyter-protocol`): `Channel`
   (shell/iopub/stdin/control/heartbeat), `Header`, `Envelope`
   (`header` / `parent_header` / `metadata` / `content` / `buffers`),
   `Message`, and the `msg_type` vocabulary. `metadata` and `content` are
   `EntityMap` / `Box<dyn Reflect>` — JSON shapes only on the wire; actual
   JSON (de)serialization lives in a serde_json adapter behind the
   `serde-json` feature (ADR 0016 discipline: no JSON type in the domain).
   `EnvelopeSigner` is a port (HMAC lives in an adapters-only implementation
   later); the in-process default is unsigned.
2. **nbformat v4 notebook = a pure-JSON `EntityMap` tree** (`Notebook` newtype
   with well-known-key accessors: `cells`, `metadata`, `nbformat`,
   `nbformat_minor`; cell keys `id`, `cell_type`, `source`, `outputs`,
   `execution_count`, `metadata`). "Pure JSON" is enforced by construction:
   only maps / sequences / strings / numbers / bools / null (unit) exist in
   the tree. `NotebookCodec` is a port with explicit `from_json` / `to_json`;
   the serde_json adapter implements it. The server stores and passes the
   notebook document opaquely — it never interprets cells.
3. **The kernel receives only `code` + `cell_id` + flags.** The domain models
   this as `ExecuteRequest::from_content` parsing the `execute_request`
   content map (`code`, `cell_id`, `silent`, `store_history`, `allow_stdin`,
   `stop_on_error`, `user_expressions`). Cell/notebook `metadata` fields remain
   in the shapes for protocol fidelity, but the dyn-rt core never requires
   them: everything dyn-rt needs travels inside the code string.
4. **dyn-rt directives live in code-cell markdown.** A notebook bound to a
   dyn-rt kernel has markdown code cells; the kernel parses the code with
   `dyn-rt-comrak-markdown` and interprets directives from the AST. This
   replaces the nbformat extension (iceboxed) and, with it, the locator /
   reference / contents-routing 4-step pipeline: those collapse into a
   md-router-kernel inside the server. nbformat itself is never modified, so
   vanilla notebooks work unchanged in both directions.
5. **Layout**: runtime crates (jupyter-protocol, jupyter-server, and later
   the fn / jsonpath kernels) live under `libs/rust/runtime/` so the
   data-shape vs runtime split is visible. The hybrid modules (schema,
   manipulation, metadatamodel) stay at `libs/rust/<module>/` when copied
   back from `main` — they are both shape and runtime. Workspace members are
   explicit for the top level plus `libs/rust/runtime/*`.

## Consequences

- A vanilla client + vanilla notebook through our server behaves exactly like
  stock Jupyter (compatibility gate); dyn-rt power unlocks only when a notebook
  is bound to a dyn-rt kernel and its code cells carry directives.
- Function invocation never ships pointers: functions are registered with the
  kernel beforehand; the markdown names them and carries args as data.
- The REST/WS surface (`/api/kernels`, `/api/kernelspecs`, `/api/sessions`,
  `/api/contents/*`, WS `/api/kernels/{id}/channels`) is modeled as ports
  (`KernelManager`, `KernelProvisioner`, `SessionManager`, `ContentsService`,
  channel bus) in the jupyter-server crate; in-process adapters first, ZMQ/WS
  adapters later without touching the domain.
