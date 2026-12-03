//! Adapters for the notebook-runtime module (ADR 0011), organized by the port they
//! implement: `locators/` (Locator impls), `contexts/` (Context impls),
//! `kernels/` (KernelDispatcher impls), `runtimes/` (complete runtime
//! compositions), `sinks/` (EventSink impls — the streaming channel);
//! the rest stays flat here — `nbformat` is the general-purpose
//! official-schema validation + JSON↔reflect bridge (behind `file-store`),
//! `block_on` is a std-only driver for the ports' boxed futures.

pub mod block_on;
pub mod contexts;
pub mod hooks;
pub mod kernels;
pub mod keys;
pub mod kind;
pub mod locators;
#[cfg(feature = "file-store")]
pub mod nbformat;
pub mod run;
pub mod runtimes;
pub mod sinks;
