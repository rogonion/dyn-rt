//! dyn-rt jupyter-server module (ADR 0019): the default composed jupyter
//! server. Clients (VS Code, JupyterLab, our own test clients) only ever speak
//! the jupyter wire protocol from `dyn-rt-jupyter-protocol`; all dyn-rt
//! interpretation happens inside kernels — today the `dyn-rt-md-uri-router-kernel`
//! crate, which parses code-cell markdown directives.
//!
//! Layers, split by subdomain (`{domain|application|adapters}/server/`):
//! - `domain/server/models.rs` — REST/WS model shapes; `domain/server/ports.rs`
//!   — the five sync port roles + `ExecutionContext`/`KernelReply`/`KernelChannelBus`.
//! - `adapters/server/` — the DEFAULT adapters: contents store, kernel manager
//!   (registry + provisioner + channel listeners), session manager, the
//!   busy→outputs→idle→reply dispatch, and the composed `DefaultJupyterServer`
//!   (`inprocess.rs`). The application layer holds only the composite `Server`
//!   port's default use-case methods (see `domain/server/ports.rs`).

pub mod adapters;
pub mod application;
pub mod domain;
pub mod error;

pub use adapters::server::*;
pub use domain::server::*;
pub use error::ServerError;
