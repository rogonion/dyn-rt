//! The ports (ADR 0011): `Locator`, `Kernel` (+ `OutputStream`), `PostHandler`.
//! Definitions live here in domain; implementations live in adapters.
//!
//! The core is deliberately dumb: the runner brings the three ports together
//! and walks `locate → execute → posthandle`. There is no separate finder
//! port — `Kernel::execute` resolves the concrete kernel for a cell as the
//! first step of execution, so whoever implements `Kernel` is the registry
//! implicitly (hint → language → default). Likewise there is one
//! `PostHandler` object per runner; how it is chosen is wiring, not core.
//!
//! Async without an executor dependency and without `async-trait`: methods
//! return boxed futures ([`BoxFuture`]), which keeps every trait
//! dyn-compatible (runners hold them as `&dyn …`) and the domain std-only.
//! The futures are NOT `Send`: entity values are plain `Box<dyn Reflect>`,
//! and `Reflect` deliberately allows non-`Send` values (e.g. `RefCell`), so
//! the walker is single-task. A `Send` variant can come later as an adapter.

use std::future::Future;
use std::pin::Pin;

use super::entity::EntityMap;
use super::error::{KernelError, LocatorError, PostError};

/// A boxed future — the async signature currency of the ports.
pub type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + 'a>>;

/// Finds and resolves the notebook/cell that needs to be executed.
pub trait Locator {
    /// Resolve `reference` (an opaque `CellReference` entity: `notebook`,
    /// `cell`) into a `ResolvedCell` entity.
    fn locate<'a>(
        &'a self,
        reference: &'a EntityMap,
    ) -> BoxFuture<'a, Result<EntityMap, LocatorError>>;
}

/// An execution backend — and, implicitly, its own registry. One object per
/// runner; `execute` picks the concrete kernel for each cell internally.
pub trait Kernel {
    /// This kernel object's own descriptor entity (for a registry: the
    /// registry's identity; for a single concrete kernel: its uuid/slug/
    /// languages). The descriptor of the concrete kernel that ran a cell is
    /// on [`KernelExecution::descriptor`].
    fn descriptor(&self) -> EntityMap;

    /// The last cell this kernel executed in the current context, when the
    /// implementation tracks it (default: `None`). Lets a post handler
    /// reason about execution history without the walker passing context.
    fn last_cell(&self) -> Option<EntityMap> {
        None
    }

    /// Execute `cell` with `args`: first resolve the concrete kernel for the
    /// cell (kernel hint slug/uuid → language match → first-registered
    /// default; `require`-class hints that cannot be satisfied ⇒
    /// [`KernelError::UnsatisfiedRequirement`]; `prefer`-class hints silently
    /// upgrade/downgrade), then run it. The returned [`KernelExecution`]
    /// records which kernel ran and streams the output items.
    fn execute<'a>(
        &'a self,
        cell: &'a EntityMap,
        args: &'a EntityMap,
    ) -> BoxFuture<'a, Result<KernelExecution, KernelError>>;
}

/// One execution: which kernel ran, and the stream of its output items.
pub struct KernelExecution {
    /// Descriptor of the concrete kernel that executed the cell.
    pub descriptor: EntityMap,
    /// Output items (nbformat output maps), pulled one at a time. Owned —
    /// the walker is the single consumer; a post handler that wants to run
    /// something itself calls `Kernel::execute` and gets a fresh stream.
    pub stream: Box<dyn OutputStream>,
}

/// A stream of output items (nbformat output maps). Pulled one item at a time
/// by the walker — items are post-handled AS THEY ARRIVE, never buffered.
pub trait OutputStream {
    fn next<'a>(&'a mut self) -> BoxFuture<'a, Option<EntityMap>>;
}

/// Consumes output items — the simplest possible contract: given the output
/// `item`, either it was handled (`Ok(())`) or it was not (`Err`). The walker
/// tracks nothing (no results, no artifacts); any collection, DAG/graph
/// continuation, directives, budgets and other "notebook features" are the
/// adapter's own business. A handler that needs the other ports wires them
/// into itself at construction (the runner composes the three ports in one
/// class, so the implementor can hold the locator/kernel directly).
pub trait PostHandler {
    /// Handle one output item.
    fn handle<'a>(&'a self, item: &'a EntityMap) -> BoxFuture<'a, Result<(), PostError>>;
}
