//! jupyter-client adapters, client subdomain (ADR 0019/0024): the DEFAULT
//! adapters. `inprocess.rs` drives a `DefaultJupyterServer` directly;
//! `default_client.rs` is the composed `DefaultJupyterClient` (the default
//! `Client` impl over any `ClientTransport`).

pub mod default_client;
pub mod inprocess;

pub use default_client::*;
pub use inprocess::*;
