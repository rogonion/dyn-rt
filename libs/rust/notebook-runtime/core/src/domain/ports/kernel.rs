//! The [`Kernel`] PORT (execute ONE cell) — the LEAF kernel, split from the
//! [`KernelDispatcher`](super::dispatcher::KernelDispatcher) (ADR 0011
//! amendment 19): just as a [`SourceService`](super::source::SourceService)
//! owns cell retrieval while a [`ContentsService`](super::contents::ContentsService)
//! curates + proxies, a `Kernel` is the thing that actually EXECUTES one
//! prepared cell, while the dispatcher is the searchable kernel REGISTRY that
//! resolves each cell to a kernel and delegates. Plus the base error enum
//! [`KernelError`].

use std::fmt;

use async_trait::async_trait;
use dyn_rt_reflect::{EntityMap, box_reflect};

use super::context::Context;
use super::dispatcher::PreparedCell;
use crate::domain::nbformat::{DYNRT_KERNEL, set_dynrt};

/// Errors from the [`Kernel`] port (executing one prepared cell).
#[non_exhaustive]
#[derive(Debug)]
pub enum KernelError {
    /// No kernel / no handler for the cell's contract.
    NotFound(String),
    /// The kernel failed to execute the cell.
    Execute(String),
    /// Adapter-defined failure (unsupported signature, missing arg, budget
    /// exceeded, …), boxed; downcast via `Error::source()`.
    Adapter(Box<dyn std::error::Error>),
}

impl fmt::Display for KernelError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            KernelError::NotFound(msg) => write!(f, "no kernel found: {msg}"),
            KernelError::Execute(msg) => write!(f, "kernel execution failed: {msg}"),
            KernelError::Adapter(err) => write!(f, "adapter error: {err}"),
        }
    }
}

impl std::error::Error for KernelError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            KernelError::Adapter(err) => Some(err.as_ref()),
            _ => None,
        }
    }
}

/// A dispatcher/context-stage failure surfaces as the same mechanical kernel
/// variant (identical display strings — the stage is named by the caller).
impl From<super::dispatcher::KernelDispatcherError> for KernelError {
    fn from(err: super::dispatcher::KernelDispatcherError) -> Self {
        match err {
            super::dispatcher::KernelDispatcherError::NotFound(msg) => KernelError::NotFound(msg),
            super::dispatcher::KernelDispatcherError::Execute(msg) => KernelError::Execute(msg),
            super::dispatcher::KernelDispatcherError::Adapter(err) => KernelError::Adapter(err),
        }
    }
}

/// A KERNEL — the leaf executor: runs one prepared cell in its context and
/// returns the result entity. The dispatcher (registry) resolves WHICH kernel
/// serves a cell and records the resolved id at `metadata.dynrt.kernel`; the
/// kernel itself never redoes that lookup. The cell's kind
/// (`metadata.dynrt.contract`) is the kernel's business: `script` cells carry
/// source text for a foreign context, `callable` cells a `fn` slug + `args`
/// for same-program execution; an unserved kind is an explicit adapter
/// error, never a silent fallback.
#[async_trait(?Send)]
pub trait Kernel {
    /// Stable identity slug of this kernel (routing/introspection). Default:
    /// the type name.
    fn id(&self) -> &str {
        std::any::type_name::<Self>()
    }

    /// The kernel's descriptor entity (standard `DESC_*` keys: `id`, `kind`,
    /// `contracts`, `languages`, …). Default: id + `kind: "kernel"`.
    fn descriptor(&self) -> EntityMap {
        let mut descriptor = EntityMap::new();
        descriptor.insert("id", box_reflect(self.id().to_string()));
        descriptor.insert("kind", box_reflect("kernel".to_string()));
        descriptor
    }

    /// The kernel's ambient context (host capabilities, `dynrt:hooks`, …).
    /// Default: [`super::context::EmptyContext`].
    async fn context(&self) -> Result<Box<dyn Context>, KernelError> {
        Ok(Box::new(super::context::EmptyContext))
    }

    /// Prepare the cell for THIS kernel (default: the cell unchanged except
    /// the resolved-kernel key stamped with this kernel's id, running in
    /// [`Kernel::context`]). A leaf kernel may also edit the cell (inject
    /// default args, normalize the contract, …).
    async fn prepare(&self, cell: &EntityMap) -> Result<PreparedCell, KernelError> {
        let mut cell = cell.clone();
        set_dynrt(&mut cell, DYNRT_KERNEL, box_reflect(self.id().to_string()));
        Ok(PreparedCell {
            cell,
            context: self.context().await?,
        })
    }

    /// Execute one prepared cell in its prepared context.
    async fn execute(&self, cell: &EntityMap, ctx: &dyn Context) -> Result<EntityMap, KernelError>;

    /// Execute one prepared cell, STREAMING its outputs as
    /// [`OutputEvent`](super::channel::OutputEvent)s into `sink`. Default:
    /// run `execute` and emit a single `Result` event — every kernel is
    /// streamable; kernels with real intermediate outputs override this and
    /// emit those first, then the final `Result` (the iopub-then-reply order).
    async fn execute_events(
        &self,
        cell: &EntityMap,
        ctx: &dyn Context,
        sink: &dyn super::channel::EventSink,
    ) -> Result<EntityMap, KernelError> {
        let out = self.execute(cell, ctx).await?;
        sink.emit(super::channel::OutputEvent::Result { data: out.clone() });
        Ok(out)
    }
}
