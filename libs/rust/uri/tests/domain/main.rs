//! Domain-layer suites for dyn-rt-uri (ADR 0004/0009), mirroring `src/domain/`.

// the per-file suites use only parts of common/; silence dead_code per suite
#[allow(dead_code)]
#[path = "../common/mod.rs"]
mod common;

mod authority;
mod builder;
mod grammar;
mod ip;
mod path;
mod reference;
