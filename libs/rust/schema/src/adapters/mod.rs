//! Adapters, split by ROLE (ADR 0018 amendment 5): `server/` — the composed
//! schema runtime/provider (the hub wiring over path-notebook); `client/` —
//! consumer-side adapters, currently the `deser` text-format adapters
//! (feature `deser`, the only place serde may be imported). Re-exported flat.

pub mod client;
pub mod server;

pub use client::*;
pub use server::*;
