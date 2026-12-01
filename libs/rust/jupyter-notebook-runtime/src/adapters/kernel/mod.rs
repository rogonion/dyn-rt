//! Kernel-face adapters (server↔kernel seam implementations plus the absorbed
//! in-process execution-core adapters): `fn_kernel`/`fn_locator`/`contexts`/
//! `runtimes`/`hooks`/`keys`/`kind`/`run` are always available (the execution
//! unit is a cell in a notebook `EntityMap`; kept for path-notebook/schema);
//! `fn_backend` (feature `fn`) is the PURE fn kernel — a `KernelBackend` whose
//! only state is an fn registry (`FnRegistry` extension port), no
//! locator/dispatcher/runtime.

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
