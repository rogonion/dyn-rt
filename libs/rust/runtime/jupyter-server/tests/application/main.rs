//! Application-layer suites for jupyter-server (ADR 0004/0009). The
//! application layer now holds only the composite `Server` port's default
//! use-case methods, exercised via the domain suites (tests/domain/server.rs)
//! and the adapter suites; this target exists to keep the layer mirrored.

#[path = "../common/mod.rs"]
mod common;
