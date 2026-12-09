//! The rust-fn kernel itself (ADR 0018/0019): a LEAF `KernelBackend` over a
//! shared `Arc<FnRegistry>` + `FnContext`. On `execute_request` it extracts the
//! cell's directives (dyn-rt-md-directive) and processes every directive
//! addressed to `dynrt://rust-fn-kernel/*` in document order — `/invoke` calls
//! a registered fn, `/ctx/<op>` mutates/reads the shared context — stopping at
//! the first error (stop_on_error semantics). Each op emits an
//! `execute_result` (or in-band `error`) iopub broadcast unless `silent`.

use std::sync::Arc;

use dyn_rt_jupyter_protocol::application::{parse_execute_request, reply_envelope};
use dyn_rt_jupyter_protocol::domain::{Channel, Message, msg};
use dyn_rt_jupyter_server::domain::server::{
    ExecutionContext, KernelBackend, KernelInfo, KernelReply, LanguageInfo,
};
use dyn_rt_jupyter_server::error::ServerError;
use dyn_rt_md_directive::application::extract;
use dyn_rt_reflect::{EntityMap, Reflect, as_map, box_reflect, entity_map};

use crate::error::RustFnError;

use super::invoke::{ctx_op, is_invoke_path, op_path, parse_invoke, resolve_invoke};
use super::registry::{FnContext, FnRegistry};

/// The rust-fn leaf kernel: executes registered fns + ctx ops named by
/// directives in the code cell.
pub struct RustFnKernel {
    registry: Arc<FnRegistry>,
    ctx: FnContext,
    execution_count: i64,
    interrupted: bool,
    shutdowns: Vec<bool>,
}

impl RustFnKernel {
    /// `None` registry/ctx -> fresh internal ones (manage them via
    /// [`Self::registry`] / [`Self::ctx`]); pass shared ones to share state
    /// across kernel instances.
    pub fn new(registry: Option<Arc<FnRegistry>>, ctx: Option<FnContext>) -> Self {
        RustFnKernel {
            registry: registry.unwrap_or_else(|| Arc::new(FnRegistry::new())),
            ctx: ctx.unwrap_or_default(),
            execution_count: 0,
            interrupted: false,
            shutdowns: Vec::new(),
        }
    }

    /// The shared registry (register/remove/merge through it).
    pub fn registry(&self) -> &Arc<FnRegistry> {
        &self.registry
    }

    /// The shared session context (read-write; also mutated via ctx directives).
    pub fn ctx(&self) -> &FnContext {
        &self.ctx
    }

    /// Direct in-process call: the real native value, no wire involved.
    pub fn invoke(&self, fn_name: &str, args: &EntityMap) -> Result<Box<dyn Reflect>, RustFnError> {
        self.registry.call(fn_name, args, &self.ctx)
    }

    /// The current execution count (number of execute_requests handled).
    pub fn execution_count(&self) -> i64 {
        self.execution_count
    }

    /// Whether an interrupt was requested since the last execution.
    pub fn interrupted(&self) -> bool {
        self.interrupted
    }

    /// The shutdown/restart flags seen so far.
    pub fn shutdowns(&self) -> &[bool] {
        &self.shutdowns
    }

    /// Handles one execute_request: process every directive addressed to this
    /// kernel in document order, stopping at the first error.
    fn execute(
        &mut self,
        request: &Message,
        _ctx: &ExecutionContext,
    ) -> Result<KernelReply, ServerError> {
        let content = request
            .envelope
            .content
            .reflect_as_any()
            .downcast_ref::<EntityMap>()
            .ok_or_else(|| ServerError::InvalidRequest {
                message: "execute_request content is not a map".to_string(),
            })?;
        let exec = parse_execute_request(content)?;

        let set = extract(&exec.code).map_err(|err| ServerError::Kernel {
            message: err.to_string(),
        })?;

        self.execution_count += 1;
        self.interrupted = false;
        let count = self.execution_count;

        // process EVERY directive addressed to this kernel in document order
        // (a cell can ctx/set then invoke in one execution); stop at the first
        // error (stop_on_error semantics)
        let mut broadcasts = Vec::new();
        let mut status = "ok".to_string();
        let mut handled = 0usize;
        for directive in set.as_slice() {
            let Some(path) = op_path(directive) else {
                continue; // not addressed to us
            };
            let result: Result<Box<dyn Reflect>, RustFnError> = if is_invoke_path(&path) {
                (|| {
                    let spec = parse_invoke(directive)?;
                    let (fn_name, args) = resolve_invoke(&spec, &self.registry, &self.ctx)?;
                    self.registry.call(&fn_name, &args, &self.ctx)
                })()
            } else if let Some(op) = ctx_op(&path) {
                self.ctx_op(op, directive)
            } else {
                Err(RustFnError::InvokeParse {
                    message: format!(
                        "unknown op path {path} under dynrt://{}/",
                        crate::domain::kernel::KERNEL_AUTHORITY
                    ),
                })
            };
            handled += 1;
            match result {
                Ok(value) => {
                    if !exec.silent {
                        broadcasts.push(execute_result_msg(request, count, &value));
                    }
                }
                Err(err) => {
                    status = "error".to_string();
                    if !exec.silent {
                        broadcasts.push(error_msg(request, &err));
                    }
                    break;
                }
            }
        }
        if handled == 0 {
            status = "error".to_string();
            let err = RustFnError::InvokeParse {
                message: "no dynrt://rust-fn-kernel/* directive in cell".to_string(),
            };
            if !exec.silent {
                broadcasts.push(error_msg(request, &err));
            }
        }

        let reply = Message {
            envelope: reply_envelope(
                &request.envelope,
                msg::EXECUTE_REPLY,
                box_reflect(entity_map! {
                    "status" => status.clone(),
                    "execution_count" => count,
                    "user_expressions" => EntityMap::new(),
                }),
            ),
            channel: Channel::Shell,
        };
        Ok(KernelReply {
            reply: Some(reply),
            broadcasts,
        })
    }

    /// Runs one ctx op (`get`/`set`/`delete`/`keys`/`reset`) against the
    /// shared context, returning the value to broadcast.
    fn ctx_op(
        &self,
        op: &str,
        directive: &dyn_rt_md_directive::domain::Directive,
    ) -> Result<Box<dyn Reflect>, RustFnError> {
        let payload = directive
            .body_reflect()
            .map_err(|err| RustFnError::CtxError {
                message: err.to_string(),
            })?;
        let table = match &payload {
            Some(tree) => as_map(tree.as_ref()).ok_or_else(|| RustFnError::CtxError {
                message: "ctx payload is not a table".to_string(),
            })?,
            None => {
                // keys / reset need no payload; get/set/delete need `key`
                match op {
                    "keys" | "reset" => {
                        return self.run_ctx_op(op, None, None);
                    }
                    _ => {
                        return Err(RustFnError::CtxError {
                            message: format!("ctx/{op} directive has no body (needs key)"),
                        });
                    }
                }
            }
        };
        let key = table
            .reflect_get(&box_reflect("key".to_string()))
            .and_then(|v| v.reflect_scalar_string());
        let value = table
            .reflect_get(&box_reflect("value".to_string()))
            .map(|v| crate::application::kernel::invoke::to_native(v));
        self.run_ctx_op(op, key, value)
    }

    fn run_ctx_op(
        &self,
        op: &str,
        key: Option<String>,
        value: Option<Box<dyn Reflect>>,
    ) -> Result<Box<dyn Reflect>, RustFnError> {
        match op {
            "get" => {
                let key = key.ok_or_else(|| RustFnError::CtxError {
                    message: "ctx/get lacks a string key".to_string(),
                })?;
                self.ctx.get(&key).ok_or_else(|| RustFnError::CtxError {
                    message: format!("ctx has no key '{key}'"),
                })
            }
            "set" => {
                let key = key.ok_or_else(|| RustFnError::CtxError {
                    message: "ctx/set lacks a string key".to_string(),
                })?;
                let value = value.ok_or_else(|| RustFnError::CtxError {
                    message: format!("ctx/set for '{key}' lacks a value"),
                })?;
                self.ctx.set(&key, value.reflect_clone());
                Ok(value)
            }
            "delete" => {
                let key = key.ok_or_else(|| RustFnError::CtxError {
                    message: "ctx/delete lacks a string key".to_string(),
                })?;
                let removed = self.ctx.delete(&key);
                Ok(box_reflect(removed))
            }
            "keys" => {
                let keys = self.ctx.keys();
                Ok(box_reflect(keys))
            }
            "reset" => {
                self.ctx.reset();
                Ok(box_reflect("reset".to_string()))
            }
            other => Err(RustFnError::CtxError {
                message: format!("unknown ctx op '{other}'"),
            }),
        }
    }
}

/// Builds an iopub `execute_result` carrying the value's stable string.
fn execute_result_msg(request: &Message, count: i64, value: &dyn Reflect) -> Message {
    Message {
        envelope: reply_envelope(
            &request.envelope,
            msg::EXECUTE_RESULT,
            box_reflect(entity_map! {
                "execution_count" => count,
                "data" => entity_map! {
                    "text/plain" => value.reflect_stable_string(),
                },
                "metadata" => EntityMap::new(),
            }),
        ),
        channel: Channel::Iopub,
    }
}

/// Builds an iopub `error` message for a failed op.
fn error_msg(request: &Message, err: &RustFnError) -> Message {
    Message {
        envelope: reply_envelope(
            &request.envelope,
            msg::ERROR,
            box_reflect(entity_map! {
                "ename" => "RustFnError".to_string(),
                "evalue" => err.to_string(),
                "traceback" => Vec::<String>::new(),
            }),
        ),
        channel: Channel::Iopub,
    }
}

impl KernelBackend for RustFnKernel {
    fn info(&self) -> KernelInfo {
        KernelInfo {
            protocol_version: dyn_rt_jupyter_protocol::domain::PROTOCOL_VERSION.to_string(),
            implementation: "rust-fn-kernel".to_string(),
            language_info: LanguageInfo {
                name: "rust".to_string(),
                version: "dyn-rt".to_string(),
                mimetype: "text/plain".to_string(),
                file_extension: ".rs".to_string(),
            },
            banner: "rust-fn-kernel: execute registered rust fns via dynrt://rust-fn-kernel/invoke"
                .to_string(),
        }
    }

    fn handle(
        &mut self,
        request: &Message,
        ctx: &ExecutionContext,
    ) -> Result<KernelReply, ServerError> {
        match request.envelope.header.msg_type.as_str() {
            msg::EXECUTE_REQUEST => self.execute(request, ctx),
            msg::SHUTDOWN_REQUEST => {
                let restart = request
                    .envelope
                    .content
                    .reflect_as_any()
                    .downcast_ref::<EntityMap>()
                    .and_then(|content| content.get("restart"))
                    .and_then(|value| value.reflect_scalar_bool())
                    .unwrap_or(false);
                self.shutdowns.push(restart);
                Ok(KernelReply {
                    reply: Some(Message {
                        envelope: reply_envelope(
                            &request.envelope,
                            msg::SHUTDOWN_REPLY,
                            box_reflect(entity_map! { "restart" => restart }),
                        ),
                        channel: Channel::Shell,
                    }),
                    broadcasts: Vec::new(),
                })
            }
            msg::INTERRUPT_REQUEST => {
                self.interrupted = true;
                Ok(KernelReply {
                    reply: Some(Message {
                        envelope: reply_envelope(
                            &request.envelope,
                            msg::INTERRUPT_REPLY,
                            box_reflect(EntityMap::new()),
                        ),
                        channel: Channel::Shell,
                    }),
                    broadcasts: Vec::new(),
                })
            }
            other => Err(ServerError::InvalidRequest {
                message: format!("rust-fn-kernel does not handle msg_type: {other}"),
            }),
        }
    }

    fn interrupt(&mut self) -> Result<(), ServerError> {
        self.interrupted = true;
        Ok(())
    }

    fn shutdown(&mut self, restart: bool) -> Result<(), ServerError> {
        self.shutdowns.push(restart);
        Ok(())
    }
}
