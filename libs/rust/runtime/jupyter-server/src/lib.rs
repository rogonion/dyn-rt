//! dyn-rt jupyter-server module (ADR 0019): the default composed jupyter
//! server. Clients (VS Code, JupyterLab, our own test clients) only ever speak
//! the jupyter wire protocol from `dyn-rt-jupyter-protocol`; all dyn-rt
//! interpretation happens inside kernels — today the `dyn-rt-md-router-kernel`
//! crate, which parses code-cell markdown directives.
//!
//! Layers, split by subdomain (`{domain|application|adapters}/server/`):
//! - `domain/server/models.rs` — REST/WS model shapes; `domain/server/ports.rs`
//!   — the five sync port roles + `ExecutionContext`/`KernelReply`/`KernelChannelBus`.
//! - `application/server/` — default in-process implementations: contents
//!   store, kernel manager (registry + provisioner + channel listeners),
//!   session manager, and the busy→outputs→idle→reply message dispatch.
//! - `adapters/server/inprocess.rs` — the composed `InProcessServer`.

pub mod adapters;
pub mod application;
pub mod domain;
pub mod error;

pub use application::server::*;
pub use domain::server::*;
pub use error::ServerError;
