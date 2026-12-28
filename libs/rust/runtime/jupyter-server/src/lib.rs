//! dyn-rt jupyter-server module (ADR 0019): the default composed jupyter
//! server. Clients (VS Code, JupyterLab, our own test clients) only ever speak
//! the jupyter wire protocol from `dyn-rt-jupyter-protocol`; all dyn-rt
//! interpretation happens inside kernels — today the `dyn-rt-md-uri-router-kernel`
//! crate, which parses code-cell markdown directives.
//!
//! Layers, split by subdomain (`{domain|adapters}/server/` — no application layer; the use cases are the composite `Server` port's default methods):
//! - `domain/server/models.rs` — REST/WS model shapes; `domain/server/ports.rs`
//!   — the five ASYNC port roles (ADR 0025) + `ExecutionContext`/`KernelReply`/`KernelChannelBus`.
//! - `adapters/server/` — the DEFAULT adapters: contents store, kernel manager
//!   (registry + provisioner + channel listeners), session manager, the
//!   busy→outputs→idle→reply dispatch, and the composed `DefaultJupyterServer`
//!   (`default_server.rs`).

pub mod adapters;
pub mod domain;
pub mod error;

pub use adapters::server::*;
pub use domain::server::*;
pub use error::ServerError;
