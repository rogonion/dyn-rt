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

/// The other two ports, handed to a [`PostHandler`] by the runner so the
/// handler can construct the next execution in a DAG itself: resolve
/// follow-up references via `locator`, re-execute or inspect via `kernel`.
pub struct Ports<'a> {
    pub locator: &'a dyn Locator,
    pub kernel: &'a dyn Kernel,
}

/// Consumes output items. Core input is exactly three entities — the resolved
/// `cell`, the `kernel_descriptor` that executed it, and the output `item` —
/// plus [`Ports`] access. `handle` returns the RESULT entity for that item;
/// the walker collects these as the run's `artifacts`. There is no action
/// vocabulary and no `finish`: the runner core stays dumb, and all intelligent
/// execution (DAG/graph continuation, directives, budgets) is PostHandler
/// policy — the handler can construct the next execution itself through
/// [`Ports`] (resolve a reference via `locator`, run it via `kernel`).
pub trait PostHandler {
    /// Handle one output item; return its result entity.
    fn handle<'a>(
        &'a self,
        ports: &'a Ports<'a>,
        cell: &'a EntityMap,
        kernel_descriptor: &'a EntityMap,
        item: &'a EntityMap,
    ) -> BoxFuture<'a, Result<EntityMap, PostError>>;
}
