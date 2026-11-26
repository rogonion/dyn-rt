//! Adapters for the runner module (ADR 0011), organized by the port they
//! implement: `locators/` (Locator impls), later `kernels/`, `post/`; the
//! rest stays flat here — `testkit` holds the in-memory fakes used by tests
//! and examples, plus a std-only `block_on` for driving the ports' boxed
//! futures without pulling in an executor dependency.

pub mod locators;
pub mod testkit;
