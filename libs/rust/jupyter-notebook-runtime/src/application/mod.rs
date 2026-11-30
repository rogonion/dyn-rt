//! Application layer (ADR 0017): the message/header factory and the
//! session-boot metadata propagation. Pure functions over the domain ports.

pub mod message;
pub mod session;

pub use message::{
    error_msg, header, iso8601_from_unix, iso8601_now, next_msg_id, reply, request, status, stream,
};
pub use session::{dynrt_of, exposed_slugs, metadata_of, notebook_metadata};
