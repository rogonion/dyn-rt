//! Application-layer suites for reference-router-kernel (ADR 0004/0009),
//! mirroring `src/application/kernel/`.

#[path = "../common/mod.rs"]
mod common;

mod invoke;
mod reference_router_kernel;
mod registry;
