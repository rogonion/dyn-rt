//! dyn-rt jupyter-protocol module (ADR 0018): the Jupyter wire protocol as the
//! runtime substrate, blind to dyn-rt markdown directives (those are interpreted
//! later by the jupyter-server super-kernel over `dyn-rt-comrak-markdown`).
//!
//! - `domain.rs` — wire types: [`Channel`], [`Header`], [`Envelope`], [`Message`],
//!   the `msg` type vocabulary, and the nbformat v4 [`Notebook`] as a pure-JSON
//!   `EntityMap` tree, plus the ports [`NotebookCodec`] and [`EnvelopeSigner`].
//! - `application.rs` — use cases: notebook validation, `execute_request`
//!   parsing ([`ExecuteRequest`] — code + `cell_id` + flags only), envelope
//!   construction/reply helpers, and the default unsigned signer.
//! - `adapters/serde_json.rs` (feature `serde-json`) — the JSON codec/wire
//!   adapter. The domain never names a JSON type (ADR 0016).
//! - `error.rs` — [`JupyterProtocolError`].

pub mod adapters;
pub mod application;
pub mod domain;
pub mod error;

pub use application::*;
pub use domain::*;
pub use error::JupyterProtocolError;
