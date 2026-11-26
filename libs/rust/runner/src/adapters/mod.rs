//! Adapters for the runner module (ADR 0011), organized by the port they
//! implement: `locators/` (Locator impls), `runners/` (complete mock/real
//! runner compositions), later `kernels/`, `post/`; the rest stays flat
//! here — `block_on` is a std-only driver for the ports' boxed futures.

pub mod block_on;
pub mod locators;
pub mod runners;
