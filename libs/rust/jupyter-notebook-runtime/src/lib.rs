//! dyn-rt jupyter-notebook-runtime module (ADR 0017, role split per ADR 0018):
//! the Jupyter server/runtime layer as a three-role split —
//!
//! - `domain::wire` / `domain::models` — the universal wire contract (Jupyter
//!   Messaging Protocol v5.4 frames, nbformat cell/reference keys, `Side`
//!   tagging) shared by both seams
//! - `domain::client` — the client↔server seam (requester's life: contents,
//!   sessions, kernel client channels)
//! - `domain::server` — the hub (storage, sessions, kernel lifecycle, channel
//!   demux); the server stores the notebook documents and locates cells in them
//! - `domain::kernel` — the server↔kernel seam (`MessageSink` callback seam,
//!   `KernelBackend` with the protocol state machine as a provided
//!   `handle_request`, `KernelProvisioner`) PLUS the absorbed in-process
//!   execution core (`Locator`, `KernelDispatcher`, `Context`,
//!   `NotebookCellExecutor`, `NotebookRuntime` provider) — kept for
//!   path-notebook/schema; the fn backend no longer uses it
//! - `domain::extensions` — vendor protocol extensions (fourth role-level
//!   folder): `kernel_registry` (server-level dynamic kernel registry) and
//!   `fn_registry` (kernel-level fn registry), plus the `ServerExtension`
//!   acceptance mechanism. Extensions add to the base protocol without
//!   modifying it — vanilla clients never send the `dynrt.*` msg_types
//!
//! `application/` mirrors the roles (`server`: session boot + `cell_by_id`;
//! `client`: `ReplyWaiter`, `apply_execution_outputs`; `extensions`:
//! `dispatch_extension`; `message`: frame factory). `adapters/`, grouped by
//! what is general vs fn/notebook-specific: `server::composed` is the GENERAL
//! transport-agnostic hub (`ComposedServer` + `InMemoryContents` +
//! `ComposedChannel` — accepts any provisioner/contents/`ServerExtension`s;
//! a WS/REST/ZMQ transport is a thin shell over `ComposedChannel`),
//! `client::in_program` is the general in-program client (direct-backend mode
//! or full-pipeline `over_server` mode), `kernel::fn_backend` (feature `fn`,
//! the pure fn kernel), `extensions` (kernel-registry extension),
//! `server::file_store` (feature `file-store`), `kernel::*` (absorbed
//! execution-core adapters), `block_on`. notebook-runtime is absorbed here
//! (its folder is deleted).

pub mod adapters;
pub mod application;
pub mod domain;

// re-exported so integration tests/examples can write `#[async_trait(?Send)]`
// impls against the port traits without their own dependency entry
pub use async_trait::async_trait;
pub use domain::*;
pub use dyn_rt_reflect::entity_map;
