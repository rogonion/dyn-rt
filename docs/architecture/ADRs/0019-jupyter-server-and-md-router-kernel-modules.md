# ADR 0019 — `jupyter-server` (default composed server) and `md-router-kernel` (markdown directive kernel)

## Status

Superseded by ADR 0021 (directive syntax: URI-tagged code fences) and ADR 0022
(kernel chain: `md-uri-router-kernel` as middleware proxy, middleware vs
endpoint classification). The dot-tag / HTML-comment `md-router-kernel`
described here was rewritten from scratch as `md-uri-router-kernel`
(`libs/rust/runtime/md-uri-router-kernel/`); the old crate was removed.
Item 1 (`jupyter-server`) and item 3 (data-driven in-process flow tests) remain
accepted as written.

## Context

ADR 0018 fixed the wire layer: `dyn-rt-jupyter-protocol` implements Jupyter
Messaging Protocol 5.4 types, the nbformat notebook as a pure-JSON `EntityMap`
tree, and the fact that a kernel receives only `code` + `cell_id` + flags — so
dyn-rt metadata travels inside code-cell markdown. The `.tmp/jupyter-server-*-spec.*`
documents sketch a trait-driven server (KernelBackend / KernelProvisioner /
KernelManager / ContentsService / SessionManager, channel bus) so that vanilla
clients (VS Code, JupyterLab) work unchanged.

## Decision

1. **`libs/rust/runtime/jupyter-server` (`dyn-rt-jupyter-server`)** — the default
   composed jupyter server, organized like the protocol crate:
   `{domain|application|adapters}/server/`. `domain/server/models.rs` holds the
   REST/WS model shapes (KernelSpec, KernelModel, KernelInfo, SessionModel,
   ContentModel, Checkpoint, …); `domain/server/ports.rs` holds the five roles as
   SYNC ports (`KernelBackend`, `KernelProvisioner`, `KernelManager`,
   `ContentsService`, `SessionManager`) plus `ExecutionContext`, `KernelReply`,
   and the `KernelChannelBus` (std `mpsc` pair). Sync keeps the domain std-only;
   a future ZMQ/WS adapter wraps these ports asynchronously without touching the
   domain (ADR 0002). `application/server/` holds the default in-process
   implementations (in-memory contents store, kernel registry with provisioner,
   session manager, message dispatch with the busy→outputs→idle→reply flow);
   `adapters/server/inprocess.rs` holds the composed `DefaultJupyterServer`.
   ContentsService stores notebooks opaquely via the `NotebookCodec` port —
   it never interprets cells.
2. **`libs/rust/runtime/md-router-kernel` (`dyn-rt-md-router-kernel`)** — the md-router-kernel
   as its own module. It implements the `KernelBackend` port: on
   `execute_request` it parses `code` (markdown) with `dyn-rt-comrak-markdown`
   (`parse_with` + a `PostProcessor` that collects `dynrt` directives — HTML
   comments `<!-- dynrt:key … -->` and fenced ` ```dynrt.* ` blocks — into an
   `EntityMap`) and dispatches to a handler registry
   (`HashMap<String, Box<dyn DirectiveHandler>>`), keyed by the `dynrt:kernel`
   directive (default handler otherwise). This collapses the old
   locate→find-kernel→execute→report pipeline into the server: clients only ever
   speak the protocol; rust-fn / jsonpath-notebook plug in later as directive
   handlers, not as new protocols. Kernel selection per notebook stays at
   session creation (kernelspec name → provisioner).
3. Tests are data-driven per ADR 0004/0009, including a full in-process flow:
   contents save → session create → channel connect → `execute_request` →
   `status:busy` → outputs on iopub → `status:idle` → `execute_reply` on shell.

## Consequences

- Vanilla notebooks through the composed server behave like stock Jupyter
  (compatibility gate); dyn-rt power unlocks only in notebooks bound to a
  dyn-rt kernel whose code cells carry directives.
- No function pointers cross the wire: kernels register functions/handlers
  beforehand; markdown names them and carries args as data.
