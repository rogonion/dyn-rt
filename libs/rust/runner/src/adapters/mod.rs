//! Adapters for the runner module (ADR 0011): `testkit` holds the in-memory
//! fakes used by tests and examples, plus a std-only `block_on` for driving
//! the ports' boxed futures without pulling in an executor dependency.
//! `file_store` is the reference `Locator` over raw nbformat v4 `.ipynb`
//! files (serde_json only here, behind the `file-store` feature).

#[cfg(feature = "file-store")]
pub mod file_store;
pub mod testkit;
