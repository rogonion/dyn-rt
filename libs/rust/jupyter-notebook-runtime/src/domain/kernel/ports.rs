//! The KERNEL face (server↔kernel seam, ADR 0018): the Jupyter `MessageSink`
//! (the callback seam — the only transport abstraction), `KernelBackend` (with
//! the protocol state machine as a provided `handle_request`), and
//! `KernelProvisioner`. Plus the ABSORBED in-process execution core (from the
//! notebook-runtime module): `Locator`, `Context`, `KernelDispatcher`,
//! `NotebookCellExecutor`, and the `NotebookRuntime` provider port — the
//! vocabulary the `fn` backend is built on (execution unit = a cell inside a
//! notebook `EntityMap`; hooks/registry entries are such cells).
//!
//! Async without an executor dependency: `#[async_trait(?Send)]` desugars the
//! `async fn`s into boxed futures, keeping every trait dyn-compatible and the
//! domain free of any runtime (ADR 0002 amended).

use async_trait::async_trait;
use dyn_rt_reflect::{EntityMap, Reflect, box_reflect};

use super::error::{
    CapabilityNotFound, KernelBackendError, KernelDispatcherError, LocatorError,
    NotebookCellExecutorError, NotebookRuntimeError, ProvisionerError,
};
use crate::domain::models::{ExecutionContext, KernelInfo, KernelSpec};
use crate::domain::wire::{
    CONTENT_EXECUTION_STATE, CONTENT_STATUS, DYNRT_KERNEL, JupyterChannel, JupyterMessage,
    MSG_EXECUTE_REQUEST, MSG_KERNEL_INFO_REPLY, MSG_KERNEL_INFO_REQUEST, MSG_STATUS, STATE_BUSY,
    STATE_IDLE, reply, set_dynrt,
};

// ---------------------------------------------------------------------------
// Jupyter kernel face
// ---------------------------------------------------------------------------

/// The outgoing-message sink: the transport-agnostic `emit` of the spec — the
/// ONLY transport abstraction (the callback seam). Every message a backend
/// produces (iopub broadcasts AND shell replies) goes through here; a server
/// adapter fans it out to WebSocket clients, an in-memory adapter collects it.
pub trait MessageSink {
    fn emit(&self, msg: JupyterMessage);
}

impl<F: Fn(JupyterMessage)> MessageSink for F {
    fn emit(&self, msg: JupyterMessage) {
        self(msg)
    }
}

/// A single language runtime instance: one per launched kernel, handling
/// protocol frames. The protocol state machine is a PROVIDED `handle_request`
/// (the TS abstract class's boilerplate): it answers `kernel_info_request`,
/// wraps `execute_request` in `busy`/`idle` status broadcasts (guaranteed, even
/// on error), and delegates everything else to `on_control_or_shell`. All
/// emitted messages carry `parent_header` = the request's header.
#[async_trait(?Send)]
pub trait KernelBackend {
    /// Static metadata for `kernel_info_request`.
    fn info(&self) -> KernelInfo;

    /// Downcast hook (same pattern as `Reflect::reflect_as_any`): lets
    /// in-program code reach a kernel-level extension port — e.g.
    /// `backend.as_any().downcast_ref::<dyn FnRegistry>()` — without
    /// touching the wire. `KernelModel` itself stays the vanilla wire shape.
    fn as_any(&self) -> &dyn std::any::Any;

    /// Current execution count (backends with state override; default 0).
    fn execution_count(&self) -> u64 {
        0
    }

    /// Record one execution (unless `silent`) and return the count to stamp on
    /// `execute_input`/`execute_reply`. Default: untracked (returns 0).
    fn record_execution(&self, _silent: bool) -> u64 {
        0
    }

    /// Entry point for one incoming frame. Provided: dispatches on `msg_type`.
    async fn handle_request(
        &self,
        msg: JupyterMessage,
        ctx: &ExecutionContext,
        sink: &dyn MessageSink,
    ) -> Result<(), KernelBackendError> {
        match msg.header.msg_type.as_str() {
            MSG_KERNEL_INFO_REQUEST => {
                let info = self.info();
                let mut content = EntityMap::new();
                content.insert(CONTENT_STATUS, box_reflect("ok".to_string()));
                content.insert("protocol_version", box_reflect(info.protocol_version));
                content.insert("implementation", box_reflect(info.implementation));
                content.insert(
                    "implementation_version",
                    box_reflect(info.implementation_version),
                );
                content.insert("banner", box_reflect(info.banner));
                let mut language = EntityMap::new();
                language.insert("name", box_reflect(info.language_info.name));
                language.insert("version", box_reflect(info.language_info.version));
                language.insert("mimetype", box_reflect(info.language_info.mimetype));
                language.insert(
                    "file_extension",
                    box_reflect(info.language_info.file_extension),
                );
                content.insert("language_info", box_reflect(language));
                sink.emit(reply(
                    &msg,
                    JupyterChannel::Shell,
                    MSG_KERNEL_INFO_REPLY,
                    content,
                ));
                Ok(())
            }
            MSG_EXECUTE_REQUEST => {
                let mut busy = EntityMap::new();
                busy.insert(CONTENT_EXECUTION_STATE, box_reflect(STATE_BUSY.to_string()));
                sink.emit(reply(&msg, JupyterChannel::Iopub, MSG_STATUS, busy));
                let result = self.on_execute(msg.clone(), ctx, sink).await;
                let mut idle = EntityMap::new();
                idle.insert(CONTENT_EXECUTION_STATE, box_reflect(STATE_IDLE.to_string()));
                sink.emit(reply(&msg, JupyterChannel::Iopub, MSG_STATUS, idle));
                result
            }
            _ => self.on_control_or_shell(msg, ctx, sink).await,
        }
    }

    /// Execute one cell: emits `execute_input`, stream/result/error outputs on
    /// iopub, and the `execute_reply` on shell.
    async fn on_execute(
        &self,
        msg: JupyterMessage,
        ctx: &ExecutionContext,
        sink: &dyn MessageSink,
    ) -> Result<(), KernelBackendError>;

    /// Non-execution frames: completion, inspection, is_complete, custom RPC.
    async fn on_control_or_shell(
        &self,
        msg: JupyterMessage,
        ctx: &ExecutionContext,
        sink: &dyn MessageSink,
    ) -> Result<(), KernelBackendError>;

    /// Deliver an `input_reply` to a paused execution.
    async fn send_stdin(&self, msg: JupyterMessage) -> Result<(), KernelBackendError>;

    /// Signal the runtime to halt active evaluation without tearing down state.
    async fn interrupt(&self) -> Result<(), KernelBackendError>;

    /// Terminate; `restart: true` re-initializes clean state.
    async fn shutdown(&self, restart: bool) -> Result<(), KernelBackendError>;
}

/// Discovers available language runtimes and instantiates [`KernelBackend`]s
/// (`GET /api/kernelspecs` + kernel launch).
#[async_trait(?Send)]
pub trait KernelProvisioner {
    async fn list_specs(&self) -> Result<Vec<KernelSpec>, ProvisionerError>;

    /// Boot a backend, injecting the notebook's custom metadata (e.g.
    /// `metadata.dynrt.expose`) as host bindings.
    async fn launch(
        &self,
        kernel_name: &str,
        notebook_metadata: Option<EntityMap>,
    ) -> Result<Box<dyn KernelBackend>, ProvisionerError>;
}

// ---------------------------------------------------------------------------
// Absorbed in-process execution core (was the notebook-runtime module)
// ---------------------------------------------------------------------------

/// Finds and resolves the cell that needs to be executed, from any kind of
/// source — each locator declares what its references mean. The execution unit
/// is a cell inside a notebook `EntityMap`; references (`{notebook, cell}`,
/// `{scheme: "fn", fn, args}`, …) resolve to one.
#[async_trait(?Send)]
pub trait Locator {
    /// Stable identity slug of this locator. Default: the type name.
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

    /// Resolve `reference` (an opaque entity) into the resolved-cell entity.
    async fn locate(&self, reference: &EntityMap) -> Result<EntityMap, LocatorError>;
}

/// The execution environment a dispatcher provides. Capability lookups are
/// explicit: a miss is an error ([`CapabilityNotFound`]), never a silent default.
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

/// A cell prepared for execution: the (possibly adapter-modified) cell plus the
/// context it will run in. The cell carries the RESOLVED kernel at
/// `metadata.dynrt.kernel` — `execute` never redoes the lookup.
pub struct PreparedCell {
    pub cell: EntityMap,
    pub context: Box<dyn Context>,
}

/// The kernel DISPATCHER: the registry that resolves each cell to the concrete
/// kernel which will execute it, then executes the resolved cell. `prepare` is
/// the RESOLUTION step (cheap — a UI can call it to show executability) and
/// records the resolved kernel id at `metadata.dynrt.kernel`; `execute` runs
/// one prepared cell.
#[async_trait(?Send)]
pub trait KernelDispatcher {
    /// Stable identity slug of this dispatcher. Default: the type name.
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

    /// The dispatcher's ambient context. Default: [`EmptyContext`].
    async fn context(&self) -> Result<Box<dyn Context>, KernelDispatcherError> {
        Ok(Box::new(EmptyContext))
    }

    /// Resolve + prepare the next cell for execution. Default: the cell
    /// unchanged except the resolved-kernel key, running in `context()`.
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

/// The notebook CELL EXECUTOR port: executes exactly ONE (already located)
/// cell. Every [`KernelDispatcher`] is a cell executor (blanket impl below).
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
    set_dynrt(
        &mut out,
        crate::domain::wire::DYNRT_ARGS,
        box_reflect(args.clone()),
    );
    out
}

/// The notebook RUNTIME PROVIDER port: exposes references to the [`Locator`],
/// [`KernelDispatcher`], and [`NotebookCellExecutor`], plus setters to override
/// them. `run`/`prepare` are convenience defaults over locator + cell executor.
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
        Ok(self
            .cell_executor()
            .execute_cell(&with_args(&cell, args))
            .await?)
    }
}
