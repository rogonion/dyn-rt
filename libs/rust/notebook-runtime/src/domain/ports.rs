//! The ports (ADR 0011): `Locator`, `KernelDispatcher`, and the
//! dispatcher-provided `Context`. Definitions live here in domain;
//! implementations live in adapters.
//!
//! The core is deliberately dumb: the NotebookRuntime brings the ports
//! together and executes exactly ONE cell — `locate →
//! dispatcher.prepare(cell) → dispatcher.execute(cell, ctx)`. It has no
//! concept of hooks, streams, DAGs or budgets: those are adapter policy.
//! There is no separate finder port: resolving the concrete kernel for a
//! cell is part of `KernelDispatcher::prepare` itself (the dispatcher is
//! the registry implicitly), and no script/callable split in the port: the
//! execution kind is data in the cell (`metadata.dynrt.contract`), so
//! script vs callable semantics live purely in the adapter layer.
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

use super::entity::{EntityMap, box_reflect};
use super::error::{CapabilityNotFound, KernelDispatcherError, LocatorError};
use super::nbformat::{DYNRT_KERNEL, set_dynrt};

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

/// The execution environment a dispatcher provides. Capability lookups are
/// explicit: a miss is an error ([`CapabilityNotFound`]), never a silent
/// default. `args` parameterizes the lookup (e.g. `dynrt:dispatcher.cell` with
/// `{"id": …}`; `dom.element` with `{"selector": …}`). Reserved `dynrt:*`
/// keys are framework lineage (dispatcher); everything else is a host
/// capability, typically carried via `Native`.
#[async_trait(?Send)]
pub trait Context {
    async fn get(
        &self,
        key: &str,
        args: Option<&EntityMap>,
    ) -> Result<Box<dyn Reflect>, KernelDispatcherError>;
}

/// The default context: every lookup is [`CapabilityNotFound`].
pub struct EmptyContext;

#[async_trait(?Send)]
impl Context for EmptyContext {
    async fn get(
        &self,
        key: &str,
        _args: Option<&EntityMap>,
    ) -> Result<Box<dyn Reflect>, KernelDispatcherError> {
        Err(KernelDispatcherError::Adapter(Box::new(
            CapabilityNotFound(key.to_string()),
        )))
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

/// The kernel DISPATCHER — the port is not one concrete kernel but the thing
/// that finds one: a registry that resolves each cell to the concrete kernel
/// which will execute it, then executes the resolved cell. `NotebookRuntime`
/// only ever calls `prepare` then `execute`:
///
/// - `prepare` is the RESOLUTION step: find the concrete kernel for this
///   cell (itself, or an entry of its registry) and record its `id()` at
///   [`DYNRT_KERNEL`](super::nbformat::DYNRT_KERNEL) in the returned cell
///   (`Ok` ⇒ a kernel was found; [`KernelDispatcherError::NotFound`] ⇒ no kernel
///   exists for this cell — e.g. the cell's `metadata.dynrt.kernel` hint
///   names an unknown id). `prepare` may also edit the input cell (inject
///   default args, resolve `fn` slug / contract, normalize source, …) and
///   must provide the accompanying context (lineage under `dynrt:dispatcher.*`,
///   host capabilities, `dynrt:hooks`). It is deliberately the CHEAP step —
///   a UI can call it to show whether a cell is executable without running
///   it.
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

    /// The dispatcher's ambient context — no cell needed; answers
    /// `dynrt:dispatcher.descriptor` / `dynrt:dispatcher.kernels` for introspection
    /// plus the host capabilities. Default: [`EmptyContext`].
    async fn context(&self) -> Result<Box<dyn Context>, KernelDispatcherError> {
        Ok(Box::new(EmptyContext))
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
}
