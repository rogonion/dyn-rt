//! The `fn` kernel backend (ADR 0017/0018): a PURE [`KernelBackend`] whose only
//! state is an fn registry — no `Locator`/`KernelDispatcher`/`NotebookRuntime`
//! (the client↔server↔kernel ports express what those did). The protocol
//! state machine (busy/idle, parent correlation, execute_input/reply) is the
//! provided [`KernelBackend::handle_request`]; this impl only fills in
//! `on_execute`/`on_control_or_shell`.
//!
//! Two doors to the registry, same store (like a Python namespace):
//! - IN-PROGRAM (dyn-rt hooks, path-notebook): hold the backend and call
//!   [`FnRegistry::register_fn`], or downcast via [`KernelBackend::as_any`].
//! - WIRE (vanilla clients like VS Code can only INVOKE, never register —
//!   code text cannot carry a Rust closure): `execute_request` with
//!   `metadata.dynrt {fn: "slug", args: {…}}` (or `content.code` naming a
//!   registered slug). Args travel as an entity (JSON on a real wire).
//!
//! The server attaches the notebook cell as `ExecutionContext.cell_metadata`
//! when the request carried `content.cell_id`; its `metadata.dynrt` is the
//! fallback reference source.

use std::any::Any;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;

use async_trait::async_trait;
use dyn_rt_reflect::{EntityMap, Reflect, ReflectRef, box_reflect};

use crate::application::message::{error_msg, reply, stream};
use crate::application::server::exposed_slugs;
use crate::domain::extensions::{FnHandler, FnRegistry, FnRegistryError};
use crate::domain::kernel::{KernelBackend, KernelBackendError, MessageSink};
use crate::domain::models::{ExecutionContext, KernelInfo, LanguageInfo};
use crate::domain::wire::{
    CELL_OUTPUTS, CONTENT_CODE, CONTENT_DATA, CONTENT_EXECUTION_COUNT, CONTENT_METADATA,
    CONTENT_NAME, CONTENT_SILENT, CONTENT_STATUS, CONTENT_STORE_HISTORY, CONTENT_USER_EXPRESSIONS,
    DYNRT_ARGS, DYNRT_FN, DYNRT_FNS, DYNRT_METADATA, DYNRT_REGISTER, DYNRT_RESULT,
    DYNRT_UNREGISTER, JupyterChannel, JupyterMessage, MSG_DISPLAY_DATA, MSG_DYNRT_LIST_FNS_REPLY,
    MSG_DYNRT_LIST_FNS_REQUEST, MSG_EXECUTE_INPUT, MSG_EXECUTE_REPLY, MSG_EXECUTE_RESULT,
    MSG_IS_COMPLETE_REPLY, MSG_IS_COMPLETE_REQUEST,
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

struct FnEntry {
    required_args: Vec<String>,
    handler: FnHandler,
}

/// The fn kernel backend: a fn registry + execution count, nothing else.
pub struct FnKernelBackend {
    registry: RefCell<HashMap<String, FnEntry>>,
    order: RefCell<Vec<String>>,
    execution_count: Cell<u64>,
    info: KernelInfo,
}

impl Default for FnKernelBackend {
    fn default() -> Self {
        Self::new()
    }
}

impl FnKernelBackend {
    pub fn new() -> Self {
        FnKernelBackend {
            registry: RefCell::new(HashMap::new()),
            order: RefCell::new(Vec::new()),
            execution_count: Cell::new(0),
            info: fn_kernel_info(),
        }
    }

    pub fn with_info(info: KernelInfo) -> Self {
        FnKernelBackend {
            info,
            ..Self::new()
        }
    }
}

impl FnRegistry for FnKernelBackend {
    fn register_fn(
        &self,
        slug: &str,
        required_args: Vec<String>,
        handler: FnHandler,
    ) -> Result<(), FnRegistryError> {
        let mut registry = self.registry.borrow_mut();
        if registry.contains_key(slug) {
            return Err(FnRegistryError::FnExists(slug.to_string()));
        }
        self.order.borrow_mut().push(slug.to_string());
        registry.insert(
            slug.to_string(),
            FnEntry {
                required_args,
                handler,
            },
        );
        Ok(())
    }

    fn unregister_fn(&self, slug: &str) -> Result<(), FnRegistryError> {
        if self.registry.borrow_mut().remove(slug).is_none() {
            return Err(FnRegistryError::FnNotFound(slug.to_string()));
        }
        self.order.borrow_mut().retain(|s| s != slug);
        Ok(())
    }

    fn list_fns(&self) -> Vec<String> {
        self.order.borrow().clone()
    }

    fn has_fn(&self, slug: &str) -> bool {
        self.registry.borrow().contains_key(slug)
    }

    fn invoke_fn(&self, slug: &str, args: &EntityMap) -> Result<EntityMap, FnRegistryError> {
        let entry = self.registry.borrow().get(slug).map(|entry| FnEntryRef {
            required_args: entry.required_args.clone(),
            handler: entry.handler.clone(),
        });
        let Some(entry) = entry else {
            return Err(FnRegistryError::FnNotFound(slug.to_string()));
        };
        for required in &entry.required_args {
            if !args.contains_key(required) {
                return Err(FnRegistryError::MissingArg(required.clone()));
            }
        }
        (entry.handler)(args).map_err(FnRegistryError::HandlerFailed)
    }
}

/// The `metadata.dynrt` reference of a request: the message metadata first,
/// else the server-attached cell metadata (`content.cell_id` flow).
fn dynrt_of(msg: &JupyterMessage, ctx: &ExecutionContext) -> Option<EntityMap> {
    let from_msg = msg
        .metadata
        .get(DYNRT_METADATA)
        .and_then(|v| v.reflect_as_any().downcast_ref::<EntityMap>().cloned());
    from_msg.or_else(|| {
        ctx.cell_metadata.as_ref().and_then(|cell| {
            cell.get(DYNRT_METADATA)
                .and_then(|v| v.reflect_as_any().downcast_ref::<EntityMap>().cloned())
        })
    })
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
                .get(CONTENT_NAME)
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
                    ReflectRef::Sequence(seq) => seq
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

fn execute_reply_content(status: &str, count: u64, store_history: bool) -> EntityMap {
    let mut content = EntityMap::new();
    content.insert(CONTENT_STATUS, box_reflect(status.to_string()));
    content.insert(CONTENT_EXECUTION_COUNT, box_reflect(count as i64));
    content.insert(CONTENT_STORE_HISTORY, box_reflect(store_history));
    content.insert(CONTENT_USER_EXPRESSIONS, box_reflect(EntityMap::new()));
    content
}

/// Emit the shell `execute_reply` for a failure (with ename/evalue/traceback).
fn emit_error_reply(
    msg: &JupyterMessage,
    sink: &dyn MessageSink,
    count: u64,
    ename: &str,
    evalue: String,
) {
    sink.emit(error_msg(msg, ename, &evalue, vec![evalue.clone()]));
    let mut content = execute_reply_content("error", count, !silent_of(msg));
    content.insert("ename", box_reflect(ename.to_string()));
    content.insert("evalue", box_reflect(evalue.clone()));
    content.insert("traceback", box_reflect(vec![evalue]));
    sink.emit(reply(
        msg,
        JupyterChannel::Shell,
        MSG_EXECUTE_REPLY,
        content,
    ));
}

#[async_trait(?Send)]
impl KernelBackend for FnKernelBackend {
    fn as_any(&self) -> &dyn Any {
        self
    }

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
        // execute_input on iopub (skipped when silent)
        if !silent_of(&msg) {
            let mut input = EntityMap::new();
            if let Some(code) = msg.content.get(CONTENT_CODE) {
                input.insert(CONTENT_CODE, code.reflect_clone());
            }
            input.insert(CONTENT_EXECUTION_COUNT, box_reflect(count as i64));
            sink.emit(reply(&msg, JupyterChannel::Iopub, MSG_EXECUTE_INPUT, input));
        }
        let dynrt = dynrt_of(&msg, ctx);

        // fn registration over the wire is refused explicitly — a vanilla
        // client can only invoke; registration is the in-program FnRegistry door
        if let Some(dynrt) = &dynrt {
            if dynrt.contains_key(DYNRT_REGISTER) || dynrt.contains_key(DYNRT_UNREGISTER) {
                emit_error_reply(
                    &msg,
                    sink,
                    count,
                    "RegistrationUnsupported",
                    "fn registration is in-program only (FnRegistry port); wire clients invoke via metadata.dynrt.fn".to_string(),
                );
                return Ok(());
            }
        }

        // metadata.dynrt.expose slugs (notebook ∪ cell ∪ message) must be registered
        let mut slugs = exposed_slugs(&ctx.notebook_metadata, ctx.cell_metadata.as_ref());
        slugs.extend(exposed_slugs(&msg.metadata, None));
        slugs.dedup();
        for slug in &slugs {
            if !self.has_fn(slug) {
                emit_error_reply(
                    &msg,
                    sink,
                    count,
                    "ExposedFunctionNotFound",
                    format!("exposed fn slug {slug:?} is not registered"),
                );
                return Ok(());
            }
        }

        // resolve the invocation: metadata.dynrt.fn slug first, else content.code
        // when it names a registered slug
        let slug = dynrt
            .as_ref()
            .and_then(|d| d.get(DYNRT_FN).and_then(|v| v.reflect_scalar_string()))
            .or_else(|| {
                msg.content
                    .get(CONTENT_CODE)
                    .and_then(|v| v.reflect_scalar_string())
                    .filter(|code| self.has_fn(code))
            });
        let Some(slug) = slug else {
            emit_error_reply(
                &msg,
                sink,
                count,
                "FnNotFound",
                "no fn slug: set metadata.dynrt.fn or use content.code naming a registered slug"
                    .to_string(),
            );
            return Ok(());
        };
        let args = dynrt
            .as_ref()
            .and_then(|d| d.get(DYNRT_ARGS))
            .and_then(|v| v.reflect_as_any().downcast_ref::<EntityMap>().cloned())
            .unwrap_or_default();

        // run the handler (checking required args first) via the FnRegistry
        // port — the same call a local in-process executor makes
        match self.invoke_fn(&slug, &args) {
            Err(err) => {
                let (ename, evalue) = match &err {
                    FnRegistryError::FnNotFound(_) => {
                        ("FnNotFound", format!("fn slug {slug:?} is not registered"))
                    }
                    FnRegistryError::MissingArg(arg) => (
                        "FnMissingArg",
                        format!("missing required arg {arg:?} for fn {slug:?}"),
                    ),
                    FnRegistryError::HandlerFailed(message) => {
                        ("FnExecutionFailed", message.clone())
                    }
                    other => ("FnExecutionFailed", other.to_string()),
                };
                emit_error_reply(&msg, sink, count, ename, evalue);
                return Ok(());
            }
            Ok(output) => {
                let mut errored = false;
                if let Some(outputs) = output.get(CELL_OUTPUTS) {
                    if let ReflectRef::Sequence(seq) = outputs.reflect_ref() {
                        for item in seq.reflect_iter() {
                            if let Some(output) = item.reflect_as_any().downcast_ref::<EntityMap>()
                            {
                                if emit_output(&msg, output, sink) {
                                    errored = true;
                                }
                            }
                        }
                    }
                } else {
                    // a bare result entity becomes one execute_result
                    // (text/plain = its stable string form)
                    let mut data = EntityMap::new();
                    data.insert("text/plain", box_reflect(output.reflect_stable_string()));
                    let mut content = EntityMap::new();
                    content.insert(CONTENT_EXECUTION_COUNT, box_reflect(count as i64));
                    content.insert(CONTENT_DATA, box_reflect(data));
                    content.insert(CONTENT_METADATA, box_reflect(EntityMap::new()));
                    sink.emit(reply(
                        &msg,
                        JupyterChannel::Iopub,
                        MSG_EXECUTE_RESULT,
                        content,
                    ));
                }
                let mut reply_content = execute_reply_content(
                    if errored { "error" } else { "ok" },
                    count,
                    !silent_of(&msg),
                );
                // the extension result payload: the handler's whole result
                // entity rides the reply (DYNRT_RESULT) so callers like
                // path-notebook/schema get a real entity back, not just the
                // display text on iopub
                reply_content.insert(DYNRT_RESULT, box_reflect(output));
                if errored {
                    reply_content.insert("ename", box_reflect("ExecutionError".to_string()));
                    reply_content.insert(
                        "evalue",
                        box_reflect("cell output contained an error".to_string()),
                    );
                    reply_content.insert("traceback", box_reflect(Vec::<String>::new()));
                }
                sink.emit(reply(
                    &msg,
                    JupyterChannel::Shell,
                    MSG_EXECUTE_REPLY,
                    reply_content,
                ));
                Ok(())
            }
        }
    }

    async fn on_control_or_shell(
        &self,
        msg: JupyterMessage,
        _ctx: &ExecutionContext,
        sink: &dyn MessageSink,
    ) -> Result<(), KernelBackendError> {
        match msg.header.msg_type.as_str() {
            MSG_IS_COMPLETE_REQUEST => {
                let mut content = EntityMap::new();
                content.insert(CONTENT_STATUS, box_reflect("complete".to_string()));
                sink.emit(reply(
                    &msg,
                    JupyterChannel::Shell,
                    MSG_IS_COMPLETE_REPLY,
                    content,
                ));
                Ok(())
            }
            // kernel-bound extension op: list the registered fn slugs
            MSG_DYNRT_LIST_FNS_REQUEST => {
                let mut content = EntityMap::new();
                content.insert(CONTENT_STATUS, box_reflect("ok".to_string()));
                content.insert(
                    DYNRT_FNS,
                    box_reflect(self.list_fns().into_iter().collect::<Vec<_>>()),
                );
                sink.emit(reply(
                    &msg,
                    JupyterChannel::Shell,
                    MSG_DYNRT_LIST_FNS_REPLY,
                    content,
                ));
                Ok(())
            }
            _ => Err(KernelBackendError::UnsupportedMessage(
                msg.header.msg_type.clone(),
            )),
        }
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

/// Borrowed view of a registry entry (avoids holding the RefCell across the
/// handler call).
struct FnEntryRef {
    required_args: Vec<String>,
    handler: FnHandler,
}
