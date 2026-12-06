//! jupyter-server domain, split by subdomain (ADR 0019). Currently only
//! `server/`; an `nbformat/` side would hold notebook-specific server shapes.

pub mod server;

pub use server::*;
