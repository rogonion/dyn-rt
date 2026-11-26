//! Adapters for the runner module (ADR 0011): `testkit` holds the in-memory
//! fakes used by tests and examples, plus a std-only `block_on` for driving
//! the ports' boxed futures without pulling in an executor dependency.

pub mod testkit;
