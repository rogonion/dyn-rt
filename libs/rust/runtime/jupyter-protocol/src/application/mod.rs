//! jupyter-protocol application, split by subdomain (ADR 0018): `nbformat/`
//! (notebook validation) and `server/` (message/envelope/execute_request).

pub mod nbformat;
pub mod server;

pub use nbformat::*;
pub use server::*;
