//! Runner domain (ADR 0011): entities, nbformat key contract, ports, errors.
//! Std-only plus `dyn-rt-reflect` (entity values are `Box<dyn Reflect>`).

pub mod entity;
pub mod error;
pub mod nbformat;
pub mod ports;

pub use entity::{EntityMap, box_reflect};
pub use error::{KernelError, LocatorError, PostError, RunnerError};
pub use ports::{BoxFuture, Kernel, KernelExecution, Locator, OutputStream, PostHandler};
