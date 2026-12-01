# ADR 0018 — jupyter-notebook-runtime role split (client/server/kernel) and absorption of notebook-runtime

- Status: accepted
- Date: 2026-11-30
- Amends: ADR 0011 (notebook-runtime module — absorbed, folder deleted), ADR 0017 (jupyter-notebook-runtime module), ADR 0002 (layering), ADR 0007 (module org), ADR 0009 (test org)
- Reference specs (in `.tmp/`, not normative): jupyter-notebook-runtime-pivot, jupyter-server-rust-spec, jupyter-server-typescript-spec, browser-worker-kernel-implementation

## Context

ADR 0017 created `jupyter-notebook-runtime` as the wire contract + server ports layered over notebook-runtime's in-process execution core, with the `fn` backend adapter depending on the notebook-runtime crate behind the `fn` feature. Two questions remained: (1) a typical Jupyter interaction is a THREE-role flow — client ↔ server ↔ kernel (VS Code acts as client AND server; Python is the kernel) — and the module should make that seam explicit instead of mixing the client's ports into the server's; (2) with notebook-runtime unpublished and superseded, keeping two modules invites confusion about which one the fn/hooks path should target.

Vanilla Jupyter facts that shaped the split (verified against the specs): an `execute_request` carries only `code` (no cell reference) — the server stores the notebook document (ContentsService) and binds sessions path↔kernel; our extension is `content.cell_id` plus the server-side cell lookup into `ExecutionContext.cell_metadata`; the client saves outputs back into the notebook document itself (PUT contents), there is no "clone" of the notebook on the wire.

## Decision

- **Three-role split inside the hexagon** (`src/domain/{client,server,kernel}/`, `src/application/{client,server}/`, `src/adapters/{client,server,kernel}/`), grouped by the seam/role each port belongs to. `wire.rs` + `models.rs` stay at the domain root as the shared contract (frames, nbformat cell/reference keys, `Side` + `declared_side(key)` tagging every contract key with its home side Client/Server/Shared). Role contents are flattened at the `domain::` root as well, so absorbed code keeps its historical paths (`domain::Locator`, `domain::KernelDispatcher`, …).
  - `client/` — the client↔server seam ports: `ContentsClient`, `SessionClient`, `KernelClient`, `ClientChannel`, `ClientError`.
  - `server/` — the hub: `KernelManager`, `ChannelConnection`, `ContentsService`, `SessionManager` + their error enums.
  - `kernel/` — the server↔kernel seam (`MessageSink`, `KernelBackend`, `KernelProvisioner`) PLUS the absorbed in-process execution core.
- **notebook-runtime is absorbed and its folder deleted** (unpublished; no backwards compatibility needed). Mapping: domain `ports.rs`/`error.rs`/`nbformat.rs` → `domain/kernel/ports.rs`, `domain/kernel/error.rs`, `domain/wire.rs` (the nbformat key constants and `set_dynrt`/`kernel_id_of` moved into the wire contract — they are contract keys, not a separate format module); adapters `kernels/`, `locators/`, `contexts/`, `runtimes/`, `hooks.rs`, `keys.rs`, `kind.rs`, `run.rs` → `adapters/kernel/` (always compiled); `locators/notebook_file_store.rs` + `nbformat.rs` → `adapters/server/locators/` + `adapters/server/nbformat.rs` behind the new `file-store` feature (serde_json + jsonschema stay adapters-only); `block_on.rs` stays at `adapters/` root. The `fn` feature of the jupyter crate no longer pulls a dependency — it only gates `adapters/kernel/fn_backend.rs`, which now bridges the crate-local execution core into `KernelBackend`.
- **Error vocabulary aligned to the role-split wording**: `KernelDispatcherError::{Execute}` → `ExecutionFailed`, the standalone `CallbackError` enum is dropped (adapter-defined failures box into `Adapter`); the wrapper enums (`NotebookCellExecutorError::Dispatcher`, `NotebookRuntimeError::{Locator, Dispatcher, CellExecutor}`) are unchanged in shape, with Display prefixes `locator error:`/`dispatcher error:`/`cell executor error:`.
- **Dependents repointed**: `path-notebook` and `schema` (feature `fn`) now depend on `dyn-rt-jupyter-notebook-runtime`; the façade drops the `notebook-runtime` / `notebook-runtime-file-store` features in favor of `jupyter-notebook-runtime` / `-fn` / `-file-store` (`dyn_rt::jupyter_notebook_runtime`). Tests moved with the code (`tests/adapters/kernel|server/…`, `tests/domain/absorbed_core.rs`), import paths rewritten to the role layout.
- **The execution unit is a cell in a notebook `EntityMap`**: hooks and path-registry (path-notebook) entries are such cells, so fn-based hooks are fully organized around the jupyter-notebook-runtime ports, not a separate module.

## Amendment 1 (same day) — vendor extensions folder + pure fn kernel

- A fourth role-level folder `domain/extensions/` (mirrored as `application/extensions/` + `adapters/extensions/`) holds vendor protocol extensions next to `client/`/`server/`/`kernel/`: `kernel_registry` (server-level `KernelRegistryProvider` port — dynamic kernel register/remove/enable/disable — plus `InMemoryKernelRegistry` and the `KernelRegistryExtension` `ServerExtension` bridge answering the `dynrt.*_kernel_*` msg_types) and `fn_registry` (kernel-level `FnRegistry` port). The base protocol is extended, never modified: the `dynrt.*` msg_types are Side::Server-tagged, vanilla clients never send them and ignore the replies; a server adapter calls `application::extensions::dispatch_extension` before forwarding a shell/control frame to a kernel.
- `KernelBackend` gains a required `as_any()` (the `Reflect` pattern) so in-program code can downcast `Box<dyn KernelBackend>` to a typed extension port; `KernelModel` stays the vanilla wire shape — no model extension.
- The `fn` backend is redone as `FnKernelBackend`: a PURE `KernelBackend` whose only state is an fn registry + execution count. No `Locator`/`KernelDispatcher`/`NotebookRuntime` on this path — the 3-role ports subsume them. Registration is in-program only (`FnRegistry::register_fn`, or the `as_any` downcast); wire clients invoke via `execute_request` + `metadata.dynrt {fn, args}` (or `content.code` naming a slug) and get an explicit `RegistrationUnsupported` error if they try to register — a vanilla client cannot carry a Rust closure as code. The absorbed execution core stays under `domain::kernel` for path-notebook/schema until they migrate to frame-based execution, then disappears.

## Consequences

- One module owns both the Jupyter wire/server layer and the in-process execution core; the client↔server and server↔kernel seams are explicit folder boundaries, and `Side` tagging documents which side each contract key belongs to.
- Server/foreign kernels (Boa, Node, a ZMQ bridge to ipykernel) implement only `domain::kernel::KernelBackend` and never touch `Locator`/`KernelDispatcher` — those serve the in-process fn path (hooks, registries) exclusively.
- Server-transport adapters (axum WebSocket/REST, MessagePort, ZMQ) remain user-written behind the same ports; this crate still ships no server-transport adapters.
- ADR 0011 is superseded by this ADR + ADR 0017; its file is kept as the historical record of the original port design.
