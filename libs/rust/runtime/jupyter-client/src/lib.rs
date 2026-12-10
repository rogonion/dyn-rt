//! dyn-rt jupyter-client module (ADR 0019): the general-purpose client face of
//! the jupyter protocol. [`DefaultJupyterClient`] offers high-level session / contents /
//! kernel calls and `execute` over a channel; all wire messages are built from
//! `dyn-rt-jupyter-protocol`, all server access behind the [`ClientTransport`]
//! port — `adapters/client/inprocess.rs` drives `dyn-rt-jupyter-server` in-process
//! today, a wire adapter later.

pub mod adapters;
pub mod application;
pub mod domain;
pub mod error;

pub use application::client::*;
pub use domain::client::*;
pub use error::ClientError;
