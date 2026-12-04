//! The [`KernelDispatcher`] PORT (find kernel + delegate): the kernel-side
//! PROXY/REGISTRY, split from the leaf [`Kernel`](super::kernel::Kernel) (ADR
//! 0011 amendment 19) — mirroring the source side, where a
//! [`SourceService`](super::source::SourceService) owns retrieval and a
//! [`ContentsService`](super::contents::ContentsService) curates + proxies. The
//! dispatcher resolves each cell to the concrete kernel which will execute it
//! (recording the resolved id at `metadata.dynrt.kernel`) and delegates
//! `execute` to it. The default searchable implementation is core's
//! `KernelRegistry` adapter. Plus the base error enum
//! [`KernelDispatcherError`] and the hook [`CallbackError`] (hooks are driven
//! by adapters around the dispatcher's `execute` call).

use std::fmt;

use async_trait::async_trait;
use dyn_rt_reflect::{EntityMap, box_reflect};

use super::context::Context;
use crate::domain::nbformat::{DYNRT_KERNEL, set_dynrt};

/// Errors from the [`KernelDispatcher`] port (which is its own registry:
/// `prepare` resolves the concrete kernel for a cell). Also the error of
/// [`Context`] lookups — the context is dispatcher-provided.
#[non_exhaustive]
#[derive(Debug)]
pub enum KernelDispatcherError {
    /// No kernel registered / matched the cell.
    NotFound(String),
    /// The dispatcher failed to execute the cell.
    Execute(String),
    /// Adapter-defined failure (unsupported signature, capability not found,
    /// budget exceeded, DAG rule, …), boxed; downcast via `Error::source()`.
    Adapter(Box<dyn std::error::Error>),
}

impl fmt::Display for KernelDispatcherError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            KernelDispatcherError::NotFound(msg) => write!(f, "no kernel found: {msg}"),
            KernelDispatcherError::Execute(msg) => write!(f, "kernel execution failed: {msg}"),
            KernelDispatcherError::Adapter(err) => write!(f, "adapter error: {err}"),
        }
    }
}

impl std::error::Error for KernelDispatcherError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            KernelDispatcherError::Adapter(err) => Some(err.as_ref()),
            _ => None,
        }
    }
}

/// `Box<dyn KernelDispatcher>` is itself a dispatcher (delegating) — so it
/// also gets the blanket `NotebookCellExecutor` impl, which is how a custom
/// dispatcher override plugs into a runtime's executor slot.
#[async_trait(?Send)]
impl<D: KernelDispatcher + ?Sized> KernelDispatcher for Box<D> {
    fn id(&self) -> &str {
        (**self).id()
    }

    fn descriptor(&self) -> EntityMap {
        (**self).descriptor()
    }

    async fn context(&self) -> Result<Box<dyn Context>, KernelDispatcherError> {
        (**self).context().await
    }

    async fn prepare(&self, cell: &EntityMap) -> Result<PreparedCell, KernelDispatcherError> {
        (**self).prepare(cell).await
    }

    async fn execute(
        &self,
        cell: &EntityMap,
        ctx: &dyn Context,
    ) -> Result<EntityMap, KernelDispatcherError> {
        (**self).execute(cell, ctx).await
    }

    async fn execute_events(
        &self,
        cell: &EntityMap,
        ctx: &dyn Context,
        sink: &dyn super::channel::EventSink,
    ) -> Result<EntityMap, KernelDispatcherError> {
        (**self).execute_events(cell, ctx, sink).await
    }
}

/// A leaf-kernel failure surfaces as the same mechanical dispatcher variant
/// (identical display strings — the stage is named by the caller).
impl From<super::kernel::KernelError> for KernelDispatcherError {
    fn from(err: super::kernel::KernelError) -> Self {
        match err {
            super::kernel::KernelError::NotFound(msg) => KernelDispatcherError::NotFound(msg),
            super::kernel::KernelError::Execute(msg) => KernelDispatcherError::Execute(msg),
            super::kernel::KernelError::Adapter(err) => KernelDispatcherError::Adapter(err),
        }
    }
}

/// Errors from hook cells executed by adapters around the dispatcher's `execute` call.
#[non_exhaustive]
#[derive(Debug)]
pub enum CallbackError {
    /// The hook call failed internally.
    Failed(String),
    /// Adapter/hook-defined failure, boxed; downcast via `Error::source()`.
    Adapter(Box<dyn std::error::Error>),
}

impl fmt::Display for CallbackError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CallbackError::Failed(msg) => write!(f, "callback failed: {msg}"),
            CallbackError::Adapter(err) => write!(f, "adapter error: {err}"),
        }
    }
}

impl std::error::Error for CallbackError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            CallbackError::Adapter(err) => Some(err.as_ref()),
            _ => None,
        }
    }
}

/// A cell prepared for execution: the (possibly adapter-modified) cell plus
/// the context it will run in. The cell carries the RESOLVED kernel (see
/// [`KernelDispatcher::prepare`]) at `metadata.dynrt.kernel` — that is why
/// the resolution lives in the cell entity and not in a separate
/// `PreparedCell` prop: `execute` never redoes the lookup.
pub struct PreparedCell {
    pub cell: EntityMap,
    pub context: Box<dyn Context>,
}

/// The kernel DISPATCHER — the proxy/registry, not one concrete kernel: it
/// resolves each cell to the concrete [`Kernel`](super::kernel::Kernel) which
/// will execute it, then delegates. `NotebookRuntime` only ever calls
/// `prepare` then `execute` on it (via the cell executor):
///
/// - `prepare` is the RESOLUTION step: find the concrete kernel for this
///   cell (itself, or an entry of its registry) and record its `id()` at
///   [`DYNRT_KERNEL`] in the returned cell (`Ok` ⇒ a kernel was found;
///   [`KernelDispatcherError::NotFound`] ⇒ no kernel exists for this cell —
///   e.g. the cell's `metadata.dynrt.kernel` hint names an unknown id).
///   `prepare` may also edit the input cell (inject default args, resolve
///   `fn` slug / contract, normalize source, …) and must provide the
///   accompanying context (lineage under `dynrt:dispatcher.*`, host
///   capabilities, `dynrt:hooks`). It is deliberately the CHEAP step — a UI
///   can call it to show whether a cell is executable without running it.
/// - `execute` runs one prepared, resolved cell in its prepared context and
///   returns the result/output entity (nbformat-key aligned; an adapter that
///   can stream signals it in the output's metadata and offers streaming
///   through its own surface). The cell's kind (`metadata.dynrt.contract`)
///   is the adapter's business: `script` cells carry source text for a
///   foreign context, `callable` cells a `fn` slug + `args` for
///   same-program execution; an unserved kind is an explicit
///   `unsupported_signature` adapter error, never a silent fallback.
///
/// Hooks (`dynrt:hooks` in the context) are driven by the ADAPTER around its
/// own `execute` calls — the runtime has no concept of them.
#[async_trait(?Send)]
pub trait KernelDispatcher {
    /// Stable identity slug of this dispatcher (routing/introspection in
    /// polyglot compositions). Default: the type name.
    fn id(&self) -> &str {
        std::any::type_name::<Self>()
    }

    /// The dispatcher's descriptor entity (standard `DESC_*` keys: `id`,
    /// `kind`, `contracts`, `languages`) for introspection and polyglot
    /// routing. Default: id + kind only.
    fn descriptor(&self) -> EntityMap {
        let mut descriptor = EntityMap::new();
        descriptor.insert("id", box_reflect(self.id().to_string()));
        descriptor.insert("kind", box_reflect("dispatcher".to_string()));
        descriptor
    }

    /// The dispatcher's ambient context — no cell needed; answers
    /// `dynrt:dispatcher.descriptor` / `dynrt:dispatcher.kernels` for introspection
    /// plus the host capabilities. Default: [`super::context::EmptyContext`].
    async fn context(&self) -> Result<Box<dyn Context>, KernelDispatcherError> {
        Ok(Box::new(super::context::EmptyContext))
    }

    /// Resolve + prepare the next cell for execution. Default: the cell
    /// unchanged except the resolved-kernel key, running in
    /// [`KernelDispatcher::context`].
    async fn prepare(&self, cell: &EntityMap) -> Result<PreparedCell, KernelDispatcherError> {
        let mut cell = cell.clone();
        set_dynrt(&mut cell, DYNRT_KERNEL, box_reflect(self.id().to_string()));
        Ok(PreparedCell {
            cell,
            context: self.context().await?,
        })
    }

    /// Execute one prepared cell in its prepared context.
    async fn execute(
        &self,
        cell: &EntityMap,
        ctx: &dyn Context,
    ) -> Result<EntityMap, KernelDispatcherError>;

    /// Execute one prepared cell, STREAMING its outputs as [`OutputEvent`]s
    /// into `sink`. Default: run `execute` and emit a single
    /// [`OutputEvent::Result`] with the returned entity — every dispatcher is
    /// streamable; adapters with real intermediate outputs (e.g. an
    /// `outputs` array on the result) override this and emit those first,
    /// then the final `Result` (the iopub-then-reply order).
    async fn execute_events(
        &self,
        cell: &EntityMap,
        ctx: &dyn Context,
        sink: &dyn super::channel::EventSink,
    ) -> Result<EntityMap, KernelDispatcherError> {
        let out = self.execute(cell, ctx).await?;
        sink.emit(super::channel::OutputEvent::Result { data: out.clone() });
        Ok(out)
    }
}
