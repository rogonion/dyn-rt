//! Kernel face: server↔kernel seam ports + absorbed in-process execution core.

pub mod error;
pub mod ports;

pub use error::{
    CapabilityNotFound, KernelBackendError, KernelDispatcherError, LocatorError,
    NotebookCellExecutorError, NotebookRuntimeError, ProvisionerError, UnsupportedSignature,
};
pub use ports::{
    Context, EmptyContext, KernelBackend, KernelDispatcher, KernelProvisioner, Locator,
    MessageSink, NotebookCellExecutor, NotebookRuntime, PreparedCell, with_args,
};
