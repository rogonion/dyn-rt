//! Frame factory — re-exported from `domain::wire` (the factory is part of the
//! wire contract, so ports don't depend on the application layer). The
//! convenience builders (`request`/`reply`/`status`/`stream`/`error_msg`) and
//! id/date helpers live there.

pub use crate::domain::wire::{
    error_msg, header, iso8601_from_unix, iso8601_now, next_msg_id, reply, request, status, stream,
};
