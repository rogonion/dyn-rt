//! Kernel-face adapters (server↔kernel seam implementations plus the absorbed
//! in-process execution-core adapters): `fn_kernel`/`fn_locator`/`contexts`/
//! `runtimes`/`hooks`/`keys`/`kind`/`run` are always available (the execution
//! unit is a cell in a notebook `EntityMap`); `fn_backend` (feature `fn`)
//! bridges a dispatcher into the wire-level `KernelBackend` port.

pub mod contexts;
#[cfg(feature = "fn")]
pub mod fn_backend;
pub mod fn_kernel;
pub mod fn_locator;
pub mod hooks;
pub mod keys;
pub mod kind;
pub mod run;
pub mod runtimes;
