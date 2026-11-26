//! Runner domain (ADR 0011): entities, run-tree types, ports, errors.
//! Std-only plus `dyn-rt-reflect` (entity values are `Box<dyn Reflect>`).

pub mod entity;
pub mod error;
pub mod ports;
pub mod run;

pub use entity::{EntityMap, box_reflect};
pub use error::{KernelError, LocatorError, PostError, RunnerError};
pub use ports::{
    BoxFuture, Kernel, KernelConnection, KernelFinder, Locator, OutputStream, PostHandler,
};
pub use run::{DEFAULT_MAX_DEPTH, PostAction, RunBudget, RunContext, RunResult};
