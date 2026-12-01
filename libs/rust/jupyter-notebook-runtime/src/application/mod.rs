//! Application layer (ADR 0017/0018), split by role: `message` (shared frame
//! factory re-export), `server` (session boot, cell location), `client`
//! (reply waiting, outputs save-back).

pub mod client;
pub mod message;
pub mod server;

pub use client::{ReplyWaiter, apply_execution_outputs};
pub use message::{
    error_msg, header, iso8601_from_unix, iso8601_now, next_msg_id, reply, request, status, stream,
};
pub use server::{cell_by_id, dynrt_of, exposed_slugs, metadata_of, notebook_metadata};
