//! Kernel face: the server↔kernel seam ports. (The absorbed in-process
//! execution core — `Locator`/`KernelDispatcher`/`NotebookRuntime` — is
//! deleted per ADR 0018 amendment 3; hook references execute as frames.)

pub mod error;
pub mod ports;

pub use error::{KernelBackendError, ProvisionerError};
pub use ports::{KernelBackend, KernelProvisioner, MessageSink};
