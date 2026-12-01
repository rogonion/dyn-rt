//! The `fn` backend adapter (ADR 0017): bridges a notebook-runtime
//! [`KernelDispatcher`] (typically `FnKernel`) into a Jupyter
//! [`KernelBackend`], so an `execute_request` runs an in-program fn cell —
//! the current setup behind dyn-rt hooks. The cell to execute is resolved from
//! the request: `ctx.cell_metadata` when the session layer attached the cell,
//! else a callable cell built from the request content + the `dynrt` reference
//! in the message metadata (`{fn, args}`). `FnBackendKernel` additionally
//! validates `metadata.dynrt.expose` slugs against the `FnKernel` registry.

use std::cell::Cell;
use std::rc::Rc;

use async_trait::async_trait;
use dyn_rt_notebook_runtime::adapters::kernels::fn_kernel::FnKernel;
use dyn_rt_notebook_runtime::domain::nbformat::{
    CELL_METADATA, CELL_OUTPUTS, CELL_SOURCE, CELL_TYPE, DYNRT_CONTRACT, DYNRT_FN, DYNRT_METADATA,
};
use dyn_rt_notebook_runtime::{KernelDispatcher, set_dynrt};
use dyn_rt_reflect::{EntityMap, Reflect, box_reflect};

use crate::application::message::{error_msg, reply, stream};
use crate::application::server::exposed_slugs;
use crate::domain::kernel::KernelBackendError;
use crate::domain::kernel::{KernelBackend, MessageSink};
use crate::domain::models::{ExecutionContext, KernelInfo, LanguageInfo};
use crate::domain::wire::{
    CONTENT_CODE, CONTENT_DATA, CONTENT_EXECUTION_COUNT, CONTENT_METADATA, CONTENT_SILENT,
    CONTENT_STATUS, CONTENT_STORE_HISTORY, CONTENT_USER_EXPRESSIONS, JupyterChannel,
    JupyterMessage, MSG_DISPLAY_DATA, MSG_EXECUTE_INPUT, MSG_EXECUTE_REPLY, MSG_EXECUTE_RESULT,
};

/// Standard kernel name/id of the fn backend.
pub const FN_KERNEL_NAME: &str = "dynrt-fn";

/// Default `KernelInfo` for the fn backend.
pub fn fn_kernel_info() -> KernelInfo {
    KernelInfo {
        protocol_version: crate::domain::wire::PROTOCOL_VERSION.to_string(),
        implementation: FN_KERNEL_NAME.to_string(),
        implementation_version: env!("CARGO_PKG_VERSION").to_string(),
        language_info: LanguageInfo {
            name: "rust".to_string(),
            version: "dyn-rt".to_string(),
            mimetype: "text/rust".to_string(),
            file_extension: ".rs".to_string(),
        },
        banner: "dyn-rt in-process fn kernel (metadata.dynrt extension)".to_string(),
    }
}

/// Resolve the cell an `execute_request` runs: `ctx.cell_metadata` when it
/// carries a cell, else a `code` cell built from the request content with the
/// `dynrt` reference taken from the message metadata. A `dynrt.fn` reference
/// marks the cell callable (`metadata.dynrt.contract = "fn"`).
fn resolve_cell(msg: &JupyterMessage, ctx: &ExecutionContext) -> EntityMap {
    let mut cell = if let Some(cell_metadata) = &ctx.cell_metadata {
        if cell_metadata.contains_key(CELL_TYPE) || dynrt_of(cell_metadata).is_some() {
            let mut cell = EntityMap::new();
            cell.insert(CELL_TYPE, box_reflect("code".to_string()));
            if let Some(code) = msg.content.get(CONTENT_CODE) {
                cell.insert(CELL_SOURCE, code.reflect_clone());
            }
            cell.insert(CELL_METADATA, box_reflect(cell_metadata.clone()));
            cell
        } else {
            build_cell(msg)
        }
    } else {
        build_cell(msg)
    };
    // a dynrt.fn reference makes the cell callable
    let has_fn_ref = cell
        .get(CELL_METADATA)
        .and_then(|m| m.reflect_as_any().downcast_ref::<EntityMap>())
        .and_then(dynrt_of)
        .is_some_and(|d| d.contains_key(DYNRT_FN));
    if has_fn_ref {
        set_dynrt(&mut cell, DYNRT_CONTRACT, box_reflect("fn".to_string()));
    }
    cell
}

/// Build a `code` cell from the request content + the message metadata's
/// `dynrt` reference.
fn build_cell(msg: &JupyterMessage) -> EntityMap {
    let mut metadata = EntityMap::new();
    if let Some(dynrt) = msg.metadata.get(DYNRT_METADATA) {
        if let Some(dynrt) = dynrt.reflect_as_any().downcast_ref::<EntityMap>() {
            metadata.insert(DYNRT_METADATA, box_reflect(dynrt.clone()));
        }
    }
    let mut cell = EntityMap::new();
    cell.insert(CELL_TYPE, box_reflect("code".to_string()));
    if let Some(code) = msg.content.get(CONTENT_CODE) {
        cell.insert(CELL_SOURCE, code.reflect_clone());
    }
    cell.insert(CELL_METADATA, box_reflect(metadata));
    cell
}

fn dynrt_of(metadata: &EntityMap) -> Option<EntityMap> {
    metadata
        .get(DYNRT_METADATA)
        .and_then(|v| v.reflect_as_any().downcast_ref::<EntityMap>().cloned())
}

fn silent_of(msg: &JupyterMessage) -> bool {
    msg.content
        .get(CONTENT_SILENT)
        .and_then(|v| v.reflect_scalar_bool())
        .unwrap_or(false)
}

/// Emit one nbformat output entity as the corresponding iopub frame. Returns
/// true when the output was an `error`.
fn emit_output(parent: &JupyterMessage, output: &EntityMap, sink: &dyn MessageSink) -> bool {
    let output_type = output
        .get("output_type")
        .and_then(|v| v.reflect_scalar_string());
    match output_type.as_deref() {
        Some("stream") => {
            let name = output
                .get("name")
                .and_then(|v| v.reflect_scalar_string())
                .unwrap_or_else(|| "stdout".to_string());
            let text = output
                .get("text")
                .and_then(|v| v.reflect_scalar_string())
                .unwrap_or_default();
            sink.emit(stream(parent, &name, &text));
            false
        }
        Some("execute_result") => {
            let mut content = EntityMap::new();
            if let Some(count) = output.get(CONTENT_EXECUTION_COUNT) {
                content.insert(CONTENT_EXECUTION_COUNT, count.reflect_clone());
            }
            if let Some(data) = output.get(CONTENT_DATA) {
                content.insert(CONTENT_DATA, data.reflect_clone());
            }
            if let Some(metadata) = output.get(CONTENT_METADATA) {
                content.insert(CONTENT_METADATA, metadata.reflect_clone());
            }
            sink.emit(reply(
                parent,
                JupyterChannel::Iopub,
                MSG_EXECUTE_RESULT,
                content,
            ));
            false
        }
        Some("display_data") => {
            let mut content = EntityMap::new();
            if let Some(data) = output.get(CONTENT_DATA) {
                content.insert(CONTENT_DATA, data.reflect_clone());
            }
            if let Some(metadata) = output.get(CONTENT_METADATA) {
                content.insert(CONTENT_METADATA, metadata.reflect_clone());
            }
            sink.emit(reply(
                parent,
                JupyterChannel::Iopub,
                MSG_DISPLAY_DATA,
                content,
            ));
            false
        }
        Some("error") => {
            let ename = output
                .get("ename")
                .and_then(|v| v.reflect_scalar_string())
                .unwrap_or_else(|| "Error".to_string());
            let evalue = output
                .get("evalue")
                .and_then(|v| v.reflect_scalar_string())
                .unwrap_or_default();
            let traceback = output
                .get("traceback")
                .map(|v| match v.reflect_ref() {
                    dyn_rt_reflect::ReflectRef::Sequence(seq) => seq
                        .reflect_iter()
                        .filter_map(|item| item.reflect_scalar_string())
                        .collect(),
                    _ => Vec::new(),
                })
                .unwrap_or_default();
            sink.emit(error_msg(parent, &ename, &evalue, traceback));
            true
        }
        _ => false,
    }
}

/// Shared execution path: emit `execute_input`, run prepare+execute through the
/// dispatcher, map the result entity's outputs to iopub frames, and finish with
/// the shell `execute_reply`.
async fn run_cell(
    dispatcher: &dyn KernelDispatcher,
    cell: &EntityMap,
    msg: &JupyterMessage,
    sink: &dyn MessageSink,
    execution_count: u64,
) -> Result<(), KernelBackendError> {
    // execute_input on iopub (skipped when silent)
    if !silent_of(msg) {
        let mut input = EntityMap::new();
        if let Some(code) = msg.content.get(CONTENT_CODE) {
            input.insert(CONTENT_CODE, code.reflect_clone());
        }
        input.insert(CONTENT_EXECUTION_COUNT, box_reflect(execution_count as i64));
        sink.emit(reply(msg, JupyterChannel::Iopub, MSG_EXECUTE_INPUT, input));
    }
    let prepared = dispatcher
        .prepare(cell)
        .await
        .map_err(|e| KernelBackendError::ExecutionFailed(format!("prepare: {e}")))?;
    let result = dispatcher
        .execute(&prepared.cell, prepared.context.as_ref())
        .await;
    match result {
        Ok(output) => {
            let mut errored = false;
            if let Some(outputs) = output.get(CELL_OUTPUTS) {
                if let dyn_rt_reflect::ReflectRef::Sequence(seq) = outputs.reflect_ref() {
                    for item in seq.reflect_iter() {
                        if let Some(output) = item.reflect_as_any().downcast_ref::<EntityMap>() {
                            if emit_output(msg, output, sink) {
                                errored = true;
                            }
                        }
                    }
                }
            } else {
                // a bare result entity becomes one execute_result (text/plain =
                // its stable string form)
                let mut data = EntityMap::new();
                data.insert("text/plain", box_reflect(output.reflect_stable_string()));
                let mut content = EntityMap::new();
                content.insert(CONTENT_EXECUTION_COUNT, box_reflect(execution_count as i64));
                content.insert(CONTENT_DATA, box_reflect(data));
                content.insert(CONTENT_METADATA, box_reflect(EntityMap::new()));
                sink.emit(reply(
                    msg,
                    JupyterChannel::Iopub,
                    MSG_EXECUTE_RESULT,
                    content,
                ));
            }
            let mut reply_content = EntityMap::new();
            reply_content.insert(
                CONTENT_STATUS,
                box_reflect(if errored { "error" } else { "ok" }.to_string()),
            );
            reply_content.insert(CONTENT_EXECUTION_COUNT, box_reflect(execution_count as i64));
            reply_content.insert(CONTENT_STORE_HISTORY, box_reflect(!silent_of(msg)));
            if errored {
                reply_content.insert("ename", box_reflect("ExecutionError".to_string()));
                reply_content.insert(
                    "evalue",
                    box_reflect("cell output contained an error".to_string()),
                );
                reply_content.insert("traceback", box_reflect(Vec::<String>::new()));
            }
            reply_content.insert(CONTENT_USER_EXPRESSIONS, box_reflect(EntityMap::new()));
            sink.emit(reply(
                msg,
                JupyterChannel::Shell,
                MSG_EXECUTE_REPLY,
                reply_content,
            ));
            Ok(())
        }
        Err(e) => {
            let ename = "ExecutionError".to_string();
            let evalue = format!("{e}");
            sink.emit(error_msg(msg, &ename, &evalue, vec![evalue.clone()]));
            let mut reply_content = EntityMap::new();
            reply_content.insert(CONTENT_STATUS, box_reflect("error".to_string()));
            reply_content.insert(CONTENT_EXECUTION_COUNT, box_reflect(execution_count as i64));
            reply_content.insert("ename", box_reflect(ename));
            reply_content.insert("evalue", box_reflect(evalue.clone()));
            reply_content.insert("traceback", box_reflect(vec![evalue]));
            sink.emit(reply(
                msg,
                JupyterChannel::Shell,
                MSG_EXECUTE_REPLY,
                reply_content,
            ));
            Ok(())
        }
    }
}

/// A Jupyter `KernelBackend` over any notebook-runtime dispatcher.
pub struct DispatcherBackend {
    pub dispatcher: Rc<dyn KernelDispatcher>,
    pub info: KernelInfo,
    execution_count: Cell<u64>,
}

impl DispatcherBackend {
    pub fn new(dispatcher: Rc<dyn KernelDispatcher>, info: KernelInfo) -> Self {
        DispatcherBackend {
            dispatcher,
            info,
            execution_count: Cell::new(0),
        }
    }
}

#[async_trait(?Send)]
impl KernelBackend for DispatcherBackend {
    fn info(&self) -> KernelInfo {
        self.info.clone()
    }

    fn execution_count(&self) -> u64 {
        self.execution_count.get()
    }

    fn record_execution(&self, silent: bool) -> u64 {
        if silent {
            self.execution_count.get()
        } else {
            let next = self.execution_count.get() + 1;
            self.execution_count.set(next);
            next
        }
    }

    async fn on_execute(
        &self,
        msg: JupyterMessage,
        ctx: &ExecutionContext,
        sink: &dyn MessageSink,
    ) -> Result<(), KernelBackendError> {
        let count = self.record_execution(silent_of(&msg));
        let cell = resolve_cell(&msg, ctx);
        run_cell(&*self.dispatcher, &cell, &msg, sink, count).await
    }

    async fn on_control_or_shell(
        &self,
        msg: JupyterMessage,
        _ctx: &ExecutionContext,
        sink: &dyn MessageSink,
    ) -> Result<(), KernelBackendError> {
        // the fn backend answers is_complete with "complete"; everything else
        // is unsupported (explicit, never a silent fallback)
        if msg.header.msg_type == crate::domain::wire::MSG_IS_COMPLETE_REQUEST {
            let mut content = EntityMap::new();
            content.insert(CONTENT_STATUS, box_reflect("complete".to_string()));
            sink.emit(reply(
                &msg,
                JupyterChannel::Shell,
                crate::domain::wire::MSG_IS_COMPLETE_REPLY,
                content,
            ));
            return Ok(());
        }
        Err(KernelBackendError::UnsupportedMessage(
            msg.header.msg_type.clone(),
        ))
    }

    async fn send_stdin(&self, _msg: JupyterMessage) -> Result<(), KernelBackendError> {
        Err(KernelBackendError::UnsupportedMessage(
            "input_reply".to_string(),
        ))
    }

    async fn interrupt(&self) -> Result<(), KernelBackendError> {
        // single-task in-process fn execution: nothing to interrupt
        Ok(())
    }

    async fn shutdown(&self, _restart: bool) -> Result<(), KernelBackendError> {
        Ok(())
    }
}

/// The fn backend over a concrete [`FnKernel`]: additionally validates the
/// `metadata.dynrt.expose` slugs (notebook- and cell-level) against the
/// kernel's fn registry before executing — the spec's metadata-driven host
/// binding resolution.
pub struct FnBackendKernel {
    backend: DispatcherBackend,
    pub kernel: Rc<FnKernel>,
}

impl FnBackendKernel {
    pub fn new(kernel: Rc<FnKernel>) -> Self {
        FnBackendKernel {
            backend: DispatcherBackend::new(kernel.clone(), fn_kernel_info()),
            kernel,
        }
    }
}

#[async_trait(?Send)]
impl KernelBackend for FnBackendKernel {
    fn info(&self) -> KernelInfo {
        self.backend.info()
    }

    fn execution_count(&self) -> u64 {
        self.backend.execution_count()
    }

    fn record_execution(&self, silent: bool) -> u64 {
        self.backend.record_execution(silent)
    }

    async fn on_execute(
        &self,
        msg: JupyterMessage,
        ctx: &ExecutionContext,
        sink: &dyn MessageSink,
    ) -> Result<(), KernelBackendError> {
        // resolve the expose list from notebook-level + cell-level + message metadata
        let mut slugs = exposed_slugs(&ctx.notebook_metadata, ctx.cell_metadata.as_ref());
        slugs.extend(exposed_slugs(&msg.metadata, None));
        slugs.dedup();
        for slug in &slugs {
            if !self.kernel.registry.contains_key(slug) {
                let count = self.record_execution(silent_of(&msg));
                let evalue = format!("exposed fn slug {slug:?} is not registered");
                sink.emit(error_msg(
                    &msg,
                    "ExposedFunctionNotFound",
                    &evalue,
                    vec![evalue.clone()],
                ));
                let mut content = EntityMap::new();
                content.insert(CONTENT_STATUS, box_reflect("error".to_string()));
                content.insert(CONTENT_EXECUTION_COUNT, box_reflect(count as i64));
                content.insert("ename", box_reflect("ExposedFunctionNotFound".to_string()));
                content.insert("evalue", box_reflect(evalue.clone()));
                content.insert("traceback", box_reflect(vec![evalue]));
                sink.emit(reply(
                    &msg,
                    JupyterChannel::Shell,
                    MSG_EXECUTE_REPLY,
                    content,
                ));
                return Ok(());
            }
        }
        let count = self.record_execution(silent_of(&msg));
        let cell = resolve_cell(&msg, ctx);
        run_cell(&*self.backend.dispatcher, &cell, &msg, sink, count).await
    }

    async fn on_control_or_shell(
        &self,
        msg: JupyterMessage,
        ctx: &ExecutionContext,
        sink: &dyn MessageSink,
    ) -> Result<(), KernelBackendError> {
        self.backend.on_control_or_shell(msg, ctx, sink).await
    }

    async fn send_stdin(&self, msg: JupyterMessage) -> Result<(), KernelBackendError> {
        self.backend.send_stdin(msg).await
    }

    async fn interrupt(&self) -> Result<(), KernelBackendError> {
        self.backend.interrupt().await
    }

    async fn shutdown(&self, restart: bool) -> Result<(), KernelBackendError> {
        self.backend.shutdown(restart).await
    }
}
