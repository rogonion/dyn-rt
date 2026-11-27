//! The ports (ADR 0011): `Locator`, `Kernel`, and the kernel-provided
//! `Context`. Definitions live here in domain; implementations live in
//! adapters.
//!
//! The core is deliberately dumb: the runner brings the ports together and
//! executes exactly ONE cell — `locate → next_context → execute` — driving
//! the context's hooks around the call. There is no finder port (locating
//! the concrete kernel for a cell happens INSIDE the adapter's `execute` —
//! whoever implements `Kernel` is the registry implicitly), no post-handler
//! port (hooks live in the context under `dynrt:hooks`), and no script /
//! callable split in the port: the execution kind is data in the cell
//! (`metadata.dynrt.contract`), so script vs callable semantics live purely
//! in the adapter layer.
//!
//! Async without an executor dependency: `async_trait(?Send)` desugars the
//! `async fn`s into boxed futures ([`BoxFuture`]), keeping every trait
//! dyn-compatible and the domain free of any runtime. The futures are NOT
//! `Send`: entity values are plain `Box<dyn Reflect>`, and `Reflect`
//! deliberately allows non-`Send` values (e.g. `RefCell`), so the runner is
//! single-task. `async-trait` is a std-only-underneath helper crate (a
//! desugaring proc-macro), allowed in domain per ADR 0002 (amended).

use std::future::Future;
use std::pin::Pin;

use async_trait::async_trait;
use dyn_rt_reflect::Reflect;

use super::entity::EntityMap;
use super::error::{CapabilityNotFound, KernelError, LocatorError};

/// A boxed future — what `async_trait(?Send)` desugars to; kept public for
/// adapters that hand-roll futures (streams, `block_on`).
pub type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + 'a>>;

/// Finds and resolves the cell that needs to be executed, from any kind of
/// source (local files, remote URLs, in-memory) — each locator declares
/// what its references mean.
#[async_trait(?Send)]
pub trait Locator {
    /// Resolve `reference` (an opaque entity, e.g. `{notebook, cell}`) into
    /// the resolved-cell entity.
    async fn locate(&self, reference: &EntityMap) -> Result<EntityMap, LocatorError>;
}

/// The execution environment a kernel provides. Capability lookups are
/// explicit: a miss is an error ([`CapabilityNotFound`]), never a silent
/// default. `args` parameterizes the lookup (e.g. `dynrt:kernel.cell` with
/// `{"id": …}`; `dom.element` with `{"selector": …}`). Reserved `dynrt:*`
/// keys are framework lineage (runner/kernel); everything else is a host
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

/// An execution backend — and, implicitly, its own registry. One execution
/// method: `execute` runs the cell by its kind (`metadata.dynrt.contract`,
/// see [`ExecutionKind`](super::run::ExecutionKind)) — `script` cells carry
/// source text for a foreign context, `callable` cells carry a `fn` slug +
/// `args` for same-program execution. Which kinds an adapter serves is the
/// adapter's business; an unserved kind is an explicit
/// [`KernelError::Adapter`] error (`unsupported_signature`), never a silent
/// fallback. Output is one entity, key-aligned with nbformat outputs; an
/// adapter that can stream signals it in the output's metadata and offers
/// streaming through its own surface/context keys.
#[async_trait(?Send)]
pub trait Kernel {
    /// The kernel's ambient context — no cell needed; answers
    /// `dynrt:kernel.descriptor` / `dynrt:kernel.kernels` for introspection
    /// plus the host capabilities. Default: [`EmptyContext`].
    async fn context(&self) -> Result<Box<dyn Context>, KernelError> {
        Ok(Box::new(EmptyContext))
    }

    /// Construct the context for the NEXT cell execution — the adapter
    /// threads lineage (`dynrt:kernel.last_cell`, `dynrt:kernel.cells`, …)
    /// into it. Called by the runner right before `execute`. Default:
    /// delegates to [`Kernel::context`].
    async fn next_context(&self, cell: &EntityMap) -> Result<Box<dyn Context>, KernelError> {
        let _ = cell;
        self.context().await
    }

    /// Execute one cell and return its result/output entity (nbformat-key
    /// aligned; possibly carrying metadata hints about more output).
    async fn execute(&self, cell: &EntityMap) -> Result<EntityMap, KernelError>;
}
