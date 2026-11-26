//! Runner domain (ADR 0011): entities, nbformat key contract, ports, run
//! dispatch types, errors. Std-only plus `dyn-rt-reflect` (entity values are
//! `Box<dyn Reflect>`).

pub mod entity;
pub mod error;
pub mod nbformat;
pub mod ports;
pub mod run;

pub use entity::{EntityMap, box_reflect};
pub use error::{CallbackError, KernelError, LocatorError, RunnerError};
pub use ports::{BoxFuture, Hook, HookFn, Hooks, Kernel, KernelExecution, Locator, OutputStream};
pub use run::{ExecutionKind, RunOutput};
