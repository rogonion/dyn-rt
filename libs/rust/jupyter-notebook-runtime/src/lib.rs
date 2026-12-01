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
//!   `NotebookCellExecutor`, `NotebookRuntime` provider) — the execution unit
//!   is a cell inside a notebook `EntityMap`; hooks and registry entries are
//!   such cells
//!
//! `application/` mirrors the roles (`server`: session boot + `cell_by_id`;
//! `client`: `ReplyWaiter`, `apply_execution_outputs`; `message`: frame
//! factory). `adapters/`: `kernel::fn_backend` (feature `fn`, the in-program fn
//! backend), `client::in_program` (the in-program client), `block_on`.
//! notebook-runtime is absorbed here (its folder is slated for deletion).

pub mod adapters;
pub mod application;
pub mod domain;

// re-exported so integration tests/examples can write `#[async_trait(?Send)]`
// impls against the port traits without their own dependency entry
pub use async_trait::async_trait;
pub use domain::*;
pub use dyn_rt_reflect::entity_map;
