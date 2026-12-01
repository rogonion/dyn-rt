//! Adapters for the jupyter-notebook-runtime module (ADR 0017/0018), grouped by
//! the role whose port they implement: `kernel/` (server↔kernel seam — the
//! absorbed execution-core adapters plus the `fn` backend), `server/` (the
//! hub — e.g. the file-store locator), `client/` (client↔server seam — e.g.
//! the in-program client). `block_on` is a std-only driver for the ports' boxed
//! futures in tests/examples/adapters. No server-transport adapters ship here:
//! users build their own in-memory or server (WebSocket/REST/ZMQ) adapters over
//! the same ports (wrap, don't rebuild).

pub mod block_on;
pub mod client;
pub mod extensions;
pub mod kernel;
pub mod server;
