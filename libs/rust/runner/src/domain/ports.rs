//! The ports (ADR 0011): `Locator`, `KernelFinder`, `Kernel`/`OutputStream`,
//! `PostHandler`. Definitions live here in domain; implementations live in
//! adapters.
//!
//! Async without an executor dependency and without `async-trait`: methods
//! return boxed futures ([`BoxFuture`]), which keeps every trait
//! dyn-compatible (registries hold `Box<dyn …>`) and the domain std-only.

use std::future::Future;
use std::pin::Pin;

use super::entity::EntityMap;
use super::error::{KernelError, LocatorError, PostError};
use super::run::{PostAction, RunContext};

/// A boxed send-able future — the async signature currency of the ports.
pub type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// Finds and resolves the notebook/cell that needs to be executed.
pub trait Locator: Send + Sync {
    /// Resolve `reference` (an opaque `CellReference` entity: `notebook`,
    /// `cell`) into a `ResolvedCell` entity.
    fn locate<'a>(
        &'a self,
        reference: &'a EntityMap,
    ) -> BoxFuture<'a, Result<EntityMap, LocatorError>>;
}

/// Finds the right kernel for a resolved cell.
pub trait KernelFinder: Send + Sync {
    /// Resolution order per cell: kernel hint (slug/uuid) → language match →
    /// first-registered default. `require`-class hints that cannot be
    /// satisfied ⇒ [`KernelError::UnsatisfiedRequirement`]; `prefer`-class
    /// silently upgrade/downgrade; unknown hint fields are ignored.
    fn find<'a>(
        &'a self,
        cell: &'a EntityMap,
    ) -> BoxFuture<'a, Result<KernelConnection, KernelError>>;
}

/// A connection to an execution backend (interpreter, worker, baked symbol
/// table, remote RPC — all invisible to the core).
pub type KernelConnection = Box<dyn Kernel>;

/// Executes one cell, returning a STREAM of output items.
pub trait Kernel: Send + Sync {
    /// Execute `cell` with `args`; the returned stream yields zero, one, or
    /// many `NbOutput` entities (many = streaming cell; consumption pace is
    /// free backpressure).
    fn execute<'a>(
        &'a self,
        cell: &'a EntityMap,
        args: &'a EntityMap,
    ) -> BoxFuture<'a, Result<Box<dyn OutputStream + Send + 'a>, KernelError>>;
}

/// A stream of output items (nbformat output maps). Pulled one item at a time
/// by the walker — items are post-handled AS THEY ARRIVE, never buffered.
pub trait OutputStream: Send {
    fn next<'a>(&'a mut self) -> BoxFuture<'a, Option<EntityMap>>;
}

/// Consumes output items and decides what happens next. May itself re-invoke
/// the locator via returned `invoke` actions — that recursion IS graph
/// execution.
pub trait PostHandler: Send + Sync {
    /// Handle one output item; return the actions to take.
    fn handle<'a>(
        &'a self,
        ctx: &'a RunContext,
        item: &'a EntityMap,
    ) -> BoxFuture<'a, Result<Vec<PostAction>, PostError>>;

    /// Called once when a stream ends; default returns no actions.
    fn finish<'a>(
        &'a self,
        ctx: &'a RunContext,
    ) -> BoxFuture<'a, Result<Vec<PostAction>, PostError>> {
        let _ = ctx;
        Box::pin(async { Ok(Vec::new()) })
    }
}
