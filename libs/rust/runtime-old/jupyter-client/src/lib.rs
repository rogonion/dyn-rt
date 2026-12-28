//! dyn-rt jupyter-client module (ADR 0019/0024): the general-purpose client
//! face of the jupyter protocol. The default `Client` implementation is the
//! adapter `adapters/client/default_client.rs` ([`DefaultJupyterClient`]):
//! high-level session / contents / kernel calls and `execute` over a channel,
//! with all wire messages built from `dyn-rt-jupyter-protocol` and all server
//! access behind the [`ClientTransport`] port —
//! `adapters/client/inprocess.rs` drives `dyn-rt-jupyter-server` in-process
//! today, a wire adapter later. The use cases are the composite `Client`
//! port's default methods (see `domain/client/ports.rs`).

pub mod adapters;
pub mod domain;
pub mod error;

pub use adapters::client::*;
pub use domain::client::*;
pub use error::ClientError;
