//! The ports (ADR 0011): `Locator` and `Kernel`. Definitions live here in
//! domain; implementations live in adapters.
//!
//! The core is deliberately dumb: the runner brings the two ports together
//! and walks `locate → dispatch on the cell's execution kind → call the
//! matching model method on the kernel`. There is no finder port (locating
//! the concrete kernel for a signature happens INSIDE the adapter's model
//! method — whoever implements `Kernel` is the registry implicitly) and no
//! post-handler port: post-processing collapses into the model call as an
//! explicit optional [`Hooks`] argument (notebook-kind adapters may also
//! embed their own walker; invocation-kind callers interpret results
//! themselves).
//!
//! Async without an executor dependency and without `async-trait`: methods
//! return boxed futures ([`BoxFuture`]), which keeps every trait
//! dyn-compatible (runners hold them as `&dyn …`) and the domain std-only.
//! The futures are NOT `Send`: entity values are plain `Box<dyn Reflect>`,
//! and `Reflect` deliberately allows non-`Send` values (e.g. `RefCell`), so
//! the runner is single-task. A `Send` variant can come later as an adapter.

use std::future::Future;
use std::pin::Pin;

use super::entity::EntityMap;
use super::error::{CallbackError, KernelError, LocatorError};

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

/// A hook — one of four forms, selected by whether it accepts an input
/// entity and whether it returns one:
/// - input `Some` → output `Some`: transform
/// - input `Some` → output `None`: sink (void)
/// - input `None` → output `Some`: producer
/// - input `None` → output `None`: pure side effect
pub trait Hook {
    fn call<'a>(
        &'a self,
        input: Option<&'a EntityMap>,
    ) -> BoxFuture<'a, Result<Option<EntityMap>, CallbackError>>;
}

/// Closure adapter for [`Hook`].
pub struct HookFn<F>(pub F);

impl<F> Hook for HookFn<F>
where
    F: for<'a> Fn(Option<&'a EntityMap>) -> BoxFuture<'a, Result<Option<EntityMap>, CallbackError>>,
{
    fn call<'a>(
        &'a self,
        input: Option<&'a EntityMap>,
    ) -> BoxFuture<'a, Result<Option<EntityMap>, CallbackError>> {
        (self.0)(input)
    }
}

/// Hooks passed explicitly to an execution model call — the collapsed
/// post-handler. An insertion-ordered map of hook key → hook (same ordering
/// rule as [`EntityMap`]). Reserved keys: `begin` (called once before
/// execution, no input), `output` (called per output item, input = the
/// item), `end` (called once after, no input). Custom keys are allowed and
/// adapter-interpreted.
pub struct Hooks(pub Vec<(String, Box<dyn Hook>)>);

impl Hooks {
    pub const BEGIN: &'static str = "begin";
    pub const OUTPUT: &'static str = "output";
    pub const END: &'static str = "end";

    pub fn new() -> Self {
        Hooks(Vec::new())
    }

    /// Insert `hook` at `key`; a duplicate key replaces in place.
    pub fn insert(&mut self, key: &str, hook: Box<dyn Hook>) {
        match self.0.iter_mut().find(|(k, _)| k == key) {
            Some((_, slot)) => *slot = hook,
            None => self.0.push((key.to_string(), hook)),
        }
    }

    pub fn get(&self, key: &str) -> Option<&dyn Hook> {
        self.0
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, h)| h.as_ref())
    }
}

impl Default for Hooks {
    fn default() -> Self {
        Hooks::new()
    }
}

/// An execution backend — and, implicitly, its own registry. The kernel port
/// presents a family of EXECUTION MODELS (one method per model, named after
/// the [`ExecutionKind`](super::run::ExecutionKind) variants); adapters
/// implement the subset they serve, and every unimplemented model returns
/// [`KernelError::UnsupportedSignature`] — never a silent fallback.
///
/// The two models cover the two execution contexts of a cell:
/// - `script` — the cell's source is code text (string or list of strings,
///   per nbformat) executed in a context DIFFERENT from the host program
///   (python, node, wasm, … on a rust host). Output is a stream of items.
/// - `callable` — same-program execution: the cell's source is empty and its
///   metadata defines a function id/slug plus expected args; the kernel runs
///   the in-program callable and returns its result entity (`Ok` with an
///   empty entity = "returns nothing"; `Err` = error return; no args =
///   empty args entity).
///
/// Both take `hooks` — the explicit post-processing callbacks the kernel
/// drives (begin/output/end).
pub trait Kernel {
    /// This kernel object's own descriptor entity (for a registry: the
    /// registry's identity; for a single concrete kernel: its uuid/slug/
    /// languages). The descriptor of the concrete kernel that ran a cell is
    /// on [`KernelExecution::descriptor`].
    fn descriptor(&self) -> EntityMap;

    /// The last cell this kernel executed in the current context, when the
    /// implementation tracks it (default: `None`). Lets callers and adapters
    /// reason about execution history without the runner passing context.
    fn last_cell(&self) -> Option<EntityMap> {
        None
    }

    /// Model `script` (execution kind [`ExecutionKind::Script`]): run `cell`
    /// in a foreign context, returning the output stream. When the hooks
    /// contain an `output` hook, the kernel drives it per item as items
    /// arrive and the returned stream is drained; otherwise the caller
    /// consumes the stream itself.
    fn script<'a>(
        &'a self,
        cell: &'a EntityMap,
        args: &'a EntityMap,
        hooks: Option<&'a Hooks>,
    ) -> BoxFuture<'a, Result<KernelExecution, KernelError>> {
        let _ = (cell, args, hooks);
        Box::pin(async { Err(KernelError::UnsupportedSignature("script".to_string())) })
    }

    /// Model `callable` (execution kind [`ExecutionKind::Callable`]): run
    /// `cell` as an in-program callable with `args`; return its result
    /// entity. The CALLER is the post-processor for the returned entity
    /// (unless an `output` hook transforms it inside the call).
    fn callable<'a>(
        &'a self,
        cell: &'a EntityMap,
        args: &'a EntityMap,
        hooks: Option<&'a Hooks>,
    ) -> BoxFuture<'a, Result<EntityMap, KernelError>> {
        let _ = (cell, args, hooks);
        Box::pin(async { Err(KernelError::UnsupportedSignature("callable".to_string())) })
    }
}

/// One `script`-model execution: which kernel ran, and the stream of its
/// output items.
pub struct KernelExecution {
    /// Descriptor of the concrete kernel that executed the cell.
    pub descriptor: EntityMap,
    /// Output items (nbformat output maps), pulled one at a time. Owned.
    pub stream: Box<dyn OutputStream>,
}

/// A stream of output items (nbformat output maps).
pub trait OutputStream {
    fn next<'a>(&'a mut self) -> BoxFuture<'a, Option<EntityMap>>;
}
