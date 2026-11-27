//! The ports (ADR 0011): `Locator`, `Kernel`, and the kernel-provided
//! `Context`. Definitions live here in domain; implementations live in
//! adapters.
//!
//! The core is deliberately dumb: the NotebookRuntime brings the ports together and
//! executes exactly ONE cell — `locate → kernel.prepare(cell) →
//! kernel.execute(cell, ctx)`. It has no concept of hooks, streams, DAGs or
//! budgets: those are adapter policy. There is no finder port (locating the
//! concrete kernel for a cell happens INSIDE the adapter's methods — whoever
//! implements `Kernel` is the registry implicitly), and no script/callable
//! split in the port: the execution kind is data in the cell
//! (`metadata.dynrt.contract`), so script vs callable semantics live purely
//! in the adapter layer.
//!
//! Async without an executor dependency: `#[async_trait(?Send)]` desugars the
//! `async fn`s into boxed futures, keeping every trait dyn-compatible and the
//! domain free of any runtime. The futures are NOT `Send`: entity values are
//! plain `Box<dyn Reflect>`, and `Reflect` deliberately allows non-`Send`
//! values (e.g. `RefCell`), so the runtime is single-task. `async-trait` is a
//! std-only-underneath helper crate (a desugaring proc-macro), allowed in
//! domain per ADR 0002 (amended).

use async_trait::async_trait;
use dyn_rt_reflect::Reflect;

use super::entity::EntityMap;
use super::error::{CapabilityNotFound, KernelError, LocatorError};

/// Finds and resolves the cell that needs to be executed, from any kind of
/// source (local files, remote URLs, in-memory) — each locator declares
/// what its references mean.
#[async_trait(?Send)]
pub trait Locator {
    /// Stable identity slug of this locator (routing/introspection in
    /// polyglot compositions). Default: the type name.
    fn id(&self) -> &str {
        std::any::type_name::<Self>()
    }

    /// Resolve `reference` (an opaque entity, e.g. `{notebook, cell}`) into
    /// the resolved-cell entity.
    async fn locate(&self, reference: &EntityMap) -> Result<EntityMap, LocatorError>;
}

/// The execution environment a kernel provides. Capability lookups are
/// explicit: a miss is an error ([`CapabilityNotFound`]), never a silent
/// default. `args` parameterizes the lookup (e.g. `dynrt:kernel.cell` with
/// `{"id": …}`; `dom.element` with `{"selector": …}`). Reserved `dynrt:*`
/// keys are framework lineage (kernel); everything else is a host
/// capability, typically carried via `Native`.
#[async_trait(?Send)]
pub trait Context {
    async fn get(
        &self,
        key: &str,
        args: Option<&EntityMap>,
    ) -> Result<Box<dyn Reflect>, KernelError>;
}

/// The default context: every lookup is [`CapabilityNotFound`].
pub struct EmptyContext;

#[async_trait(?Send)]
impl Context for EmptyContext {
    async fn get(
        &self,
        key: &str,
        _args: Option<&EntityMap>,
    ) -> Result<Box<dyn Reflect>, KernelError> {
        Err(KernelError::Adapter(Box::new(CapabilityNotFound(
            key.to_string(),
        ))))
    }
}

/// A cell prepared for execution: the (possibly adapter-modified) cell plus
/// the context it will run in.
pub struct PreparedCell {
    pub cell: EntityMap,
    pub context: Box<dyn Context>,
}

/// An execution backend — and, implicitly, its own registry. NotebookRuntime only
/// ever calls `prepare` then `execute`:
///
/// - `prepare` readies the NEXT cell for execution: the adapter may
///   add/edit the input cell (inject default args, resolve `fn` slug /
///   contract, normalize source, …) and must provide the accompanying
///   context (lineage under `dynrt:kernel.*`, host capabilities, `dynrt:hooks`).
/// - `execute` runs one prepared cell in its prepared context and returns the
///   result/output entity (nbformat-key aligned; an adapter that can stream
///   signals it in the output's metadata and offers streaming through its own
///   surface). The cell's kind (`metadata.dynrt.contract`, see
///   [`ExecutionKind`](super::run::ExecutionKind)) is the adapter's business:
///   `script` cells carry source text for a foreign context, `callable` cells
///   a `fn` slug + `args` for same-program execution; an unserved kind is an
///   explicit `unsupported_signature` adapter error, never a silent fallback.
///
/// Hooks (`dynrt:hooks` in the context) are driven by the ADAPTER around its
/// own `execute` calls — the runtime has no concept of them.
#[async_trait(?Send)]
pub trait Kernel {
    /// Stable identity slug of this kernel (routing/introspection in
    /// polyglot compositions). Default: the type name.
    fn id(&self) -> &str {
        std::any::type_name::<Self>()
    }

    /// The kernel's ambient context — no cell needed; answers
    /// `dynrt:kernel.descriptor` / `dynrt:kernel.kernels` for introspection
    /// plus the host capabilities. Default: [`EmptyContext`].
    async fn context(&self) -> Result<Box<dyn Context>, KernelError> {
        Ok(Box::new(EmptyContext))
    }

    /// Prepare the next cell for execution. Default: the cell unchanged,
    /// running in [`Kernel::context`].
    async fn prepare(&self, cell: &EntityMap) -> Result<PreparedCell, KernelError> {
        Ok(PreparedCell {
            cell: cell.clone(),
            context: self.context().await?,
        })
    }

    /// Execute one prepared cell in its prepared context.
    async fn execute(&self, cell: &EntityMap, ctx: &dyn Context) -> Result<EntityMap, KernelError>;
}
