//! Runner domain (ADR 0011): entities, the standardized key registry, the
//! nbformat key contract, ports, run dispatch types, errors. Std-only plus
//! `dyn-rt-reflect` and `async-trait` (both std-only underneath — ADR 0002
//! amended); entity values are `Box<dyn Reflect>`.

pub mod entity;
pub mod error;
pub mod keys;
pub mod nbformat;
pub mod ports;
pub mod run;

pub use entity::{EntityMap, box_reflect};
pub use error::{
    CallbackError, CapabilityNotFound, ERR_CAPABILITY_NOT_FOUND, ERR_UNSUPPORTED_SIGNATURE,
    KernelError, LocatorError, RunnerError, UnsupportedSignature,
};
pub use keys::*;
pub use ports::{BoxFuture, Context, EmptyContext, Kernel, Locator};
pub use run::{ExecutionKind, RunInfo};
