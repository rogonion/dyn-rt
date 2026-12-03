//! The ports (ADR 0011): `Locator`, `KernelDispatcher`, and the
//! dispatcher-provided `Context`. Definitions live here in domain;
//! implementations live in adapters.
//!
//! Plus two more ports (ADR 0011 amendment 6): [`NotebookCellExecutor`] —
//! what executes exactly ONE located cell — and [`NotebookRuntime`] — the
//! provider port that exposes (and lets you override) references to the
//! `Locator`, `KernelDispatcher`, and `NotebookCellExecutor`. There is no
//! application layer: the core is deliberately dumb, and the reference
//! composition lives in adapters. The core has no concept of hooks, streams,
//! DAGs or budgets: those are adapter policy. There is no separate finder
//! port: resolving the concrete kernel for a cell is part of
//! `KernelDispatcher::prepare` itself (the dispatcher is the registry
//! implicitly), and no script/callable split in the ports: the execution
//! kind is data in the cell (`metadata.dynrt.contract`), so script vs
//! callable semantics live purely in the adapter layer.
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

use super::error::{
    CapabilityNotFound, KernelDispatcherError, LocatorError, NotebookCellExecutorError,
    NotebookRuntimeError,
};
use super::nbformat::{DYNRT_ARGS, DYNRT_KERNEL, set_dynrt};
use dyn_rt_reflect::{EntityMap, box_reflect};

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

    /// The locator's descriptor entity (standard `DESC_*` keys: `id`, `kind`,
    /// `schemes`) for introspection and polyglot scheme routing. Default: id
    /// + kind only, no schemes.
    fn descriptor(&self) -> EntityMap {
        let mut descriptor = EntityMap::new();
        descriptor.insert("id", box_reflect(self.id().to_string()));
        descriptor.insert("kind", box_reflect("locator".to_string()));
        descriptor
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

/// The notebook CELL EXECUTOR port: the thing that executes exactly ONE
/// (already located) cell — `prepare_cell` is the cheap resolution check,
/// `execute_cell` runs the cell (prepare + execute underneath).
///
/// Every [`KernelDispatcher`] is a cell executor (blanket impl below —
/// prepare + execute IS cell execution), but the port is deliberately
/// separate: a runtime provider may return a CUSTOM executor (caching,
/// metering, DAG-driving, …) that is not a dispatcher at all.
#[async_trait(?Send)]
pub trait NotebookCellExecutor {
    /// The cheap executability check: resolve + prepare the cell, no execution.
    async fn prepare_cell(
        &self,
        cell: &EntityMap,
    ) -> Result<PreparedCell, NotebookCellExecutorError>;

    /// Execute exactly one cell.
    async fn execute_cell(&self, cell: &EntityMap) -> Result<EntityMap, NotebookCellExecutorError>;
}

/// Every dispatcher is a cell executor: `execute_cell` = `prepare` + `execute`.
#[async_trait(?Send)]
impl<D: KernelDispatcher + ?Sized> NotebookCellExecutor for D {
    async fn prepare_cell(
        &self,
        cell: &EntityMap,
    ) -> Result<PreparedCell, NotebookCellExecutorError> {
        Ok(self.prepare(cell).await?)
    }

    async fn execute_cell(&self, cell: &EntityMap) -> Result<EntityMap, NotebookCellExecutorError> {
        let prepared = self.prepare(cell).await?;
        Ok(self
            .execute(&prepared.cell, prepared.context.as_ref())
            .await?)
    }
}

/// Clone `cell` and set `metadata.dynrt.args = args`.
pub fn with_args(cell: &EntityMap, args: &EntityMap) -> EntityMap {
    let mut out = cell.clone();
    set_dynrt(&mut out, DYNRT_ARGS, box_reflect(args.clone()));
    out
}

/// The notebook RUNTIME PROVIDER port: an adapter that provides a runtime by
/// exposing references to the three ports — the [`Locator`] (the store), the
/// [`KernelDispatcher`] (the registry/executor backend), and the
/// [`NotebookCellExecutor`] (what actually executes one cell) — plus setters
/// to override any of them. `run`/`prepare` are convenience defaults over
/// `locator` + `cell_executor`; a provider may override them too (e.g. a
/// DAG-driving runtime).
#[async_trait(?Send)]
pub trait NotebookRuntime {
    /// Stable identity slug of this runtime provider. Default: the type name.
    fn id(&self) -> &str {
        std::any::type_name::<Self>()
    }

    fn locator(&self) -> &dyn Locator;
    fn dispatcher(&self) -> &dyn KernelDispatcher;
    fn cell_executor(&self) -> &dyn NotebookCellExecutor;

    fn set_locator(&mut self, locator: Box<dyn Locator>);
    fn set_dispatcher(&mut self, dispatcher: Box<dyn KernelDispatcher>);
    fn set_cell_executor(&mut self, executor: Box<dyn NotebookCellExecutor>);

    /// The one-call composition: locate the cell, then execute exactly that
    /// one cell.
    async fn run(&self, reference: &EntityMap) -> Result<EntityMap, NotebookRuntimeError> {
        let cell = self.locator().locate(reference).await?;
        Ok(self.cell_executor().execute_cell(&cell).await?)
    }

    /// The cheap resolution check: locate + `prepare_cell` only, never execute.
    async fn prepare(&self, reference: &EntityMap) -> Result<PreparedCell, NotebookRuntimeError> {
        let cell = self.locator().locate(reference).await?;
        Ok(self.cell_executor().prepare_cell(&cell).await?)
    }

    /// `run` with `args` embedded at `cell.metadata.dynrt.args`.
    async fn run_with_args(
        &self,
        reference: &EntityMap,
        args: &EntityMap,
    ) -> Result<EntityMap, NotebookRuntimeError> {
        let cell = self.locator().locate(reference).await?;
        let cell = with_args(&cell, args);
        Ok(self.cell_executor().execute_cell(&cell).await?)
    }
}
