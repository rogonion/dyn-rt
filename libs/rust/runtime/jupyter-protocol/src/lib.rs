//! dyn-rt jupyter-protocol module (ADR 0018): the Jupyter wire protocol as the
//! runtime substrate, blind to dyn-rt markdown directives (those are interpreted
//! later by the jupyter-server md-router-kernel over `dyn-rt-comrak-markdown`).
//!
//! Each layer is split by subdomain — `{domain|application|adapters}/{nbformat|server}`:
//!
//! - `domain/nbformat.rs` — the nbformat v4 [`Notebook`] as a pure-JSON
//!   `EntityMap` tree (+ [`JsonSeq`]) and the [`NotebookCodec`] port.
//! - `domain/server.rs` — wire types: [`Channel`], [`Header`], [`Envelope`],
//!   [`Message`], the `msg` vocabulary, [`ExecuteRequest`] (code + `cell_id` +
//!   flags only), and the [`EnvelopeSigner`] port.
//! - `application/nbformat.rs` — [`validate_notebook`].
//! - `application/server.rs` — `execute_request` parsing, envelope
//!   construction/reply helpers, the default unsigned signer.
//! - `adapters/nbformat/serde_json.rs` (feature `serde-json`) — the notebook
//!   JSON codec. The domain never names a JSON type (ADR 0016).
//! - `error.rs` — [`JupyterProtocolError`].

pub mod adapters;
pub mod application;
pub mod domain;
pub mod error;

pub use application::nbformat::*;
pub use application::server::*;
pub use domain::nbformat::*;
pub use domain::server::*;
pub use error::JupyterProtocolError;
