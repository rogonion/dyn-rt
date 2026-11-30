//! dyn-rt jupyter-notebook-runtime module (ADR 0017): the Jupyter server/runtime
//! layer as an evolution of the notebook-runtime module (ADR 0011). Where
//! notebook-runtime is the in-process execution core (Locator →
//! KernelDispatcher → cell execution over reflected entity maps),
//! this module adds the JUPYTER MESSAGING PROTOCOL (v5.4) wire types and the
//! server-side PORTS around them, so a custom Jupyter server can be built such
//! that regular clients (VS Code, JupyterLab, classic notebook) connect without
//! modification, while extended nbformat metadata (`metadata.dynrt`) is carried
//! from the `.ipynb` into the execution engine.
//!
//! The ports are deliberately TRANSPORT-AGNOSTIC (the TypeScript spec is the
//! reference): messages flow through a [`MessageSink`] (`emit`), and client
//! connections through [`ChannelConnection`] (`send`/`subscribe`/`close`).
//! In-memory, WebSocket, stdio or ZMQ implementations are all adapters behind
//! the same traits — no server-specific types appear in the ports (ADR 0002:
//! tokio/axum/zeromq may only appear in `src/adapters/` behind features; this
//! crate ships no server adapters, only the `fn` backend below).
//!
//! - `domain::wire`: `JupyterMessage`/`JupyterHeader`/`JupyterChannel` + the
//!   msg_type/content key contract (EntityMap-based, no JSON dependency)
//! - `domain::models`: `KernelInfo`/`KernelSpec`/`KernelModel`, `ContentModel`/
//!   `Checkpoint`, `SessionModel`/requests, `ExecutionContext`
//! - `domain::ports`: [`KernelBackend`] (with the protocol state machine as a
//!   provided `handle_request`: busy/idle, parent_header correlation,
//!   kernel_info_request), [`KernelProvisioner`], [`KernelManager`] +
//!   [`ChannelConnection`], [`ContentsService`], [`SessionManager`]
//! - `application`: message/header factory, notebook-metadata extraction for
//!   session boot
//! - `adapters::fn_backend` (feature `fn`): bridges a notebook-runtime
//!   `KernelDispatcher` (e.g. `FnKernel`) into a `KernelBackend` — the current
//!   in-program fn-invocation setup used for dyn-rt hooks

pub mod adapters;
pub mod application;
pub mod domain;

// re-exported so integration tests/examples can write `#[async_trait(?Send)]`
// impls against the port traits without their own dependency entry
pub use async_trait::async_trait;
pub use domain::*;
