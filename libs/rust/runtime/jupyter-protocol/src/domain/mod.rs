//! jupyter-protocol domain, split by subdomain (ADR 0018): `nbformat/` holds the
//! notebook document tree + codec port, `server/` the wire protocol types +
//! signer port.

pub mod nbformat;
pub mod server;

pub use nbformat::*;
pub use server::*;
