//! The rust-fn kernel itself (ADR 0018/0019): a `KernelBackend` (kernelspec
//! `rust-fn`) that executes registered functions named by the cell's
//! `dynrt.rust-fn-kernel.invoke` snippet. Holds an `Arc<FnRegistry>` (external
//! or default-internal — see [`RustFnKernel::registry`]); at execution it only
//! READS the registry: parse the cell, parse the invoke snippet, resolve
//! arguments (value literals / invocations), call the fn. Results and args
//! are native reflect values; only the `execute_result` broadcast renders the
//! result as text.

// Reflect values are not Send/Sync, so the registry Arc is not either — fine
// for the single-threaded in-process server.
#![allow(clippy::arc_with_non_send_sync)]

use std::sync::Arc;

use dyn_rt_comrak_markdown::adapters::comrak::ComrakParser;
use dyn_rt_jupyter_protocol::application::{parse_execute_request, reply_envelope};
use dyn_rt_jupyter_protocol::domain::{Channel, Message, msg};
use dyn_rt_jupyter_server::domain::server::{
    ExecutionContext, KernelBackend, KernelInfo, KernelReply, LanguageInfo,
};
use dyn_rt_jupyter_server::error::ServerError;
use dyn_rt_reflect::{EntityMap, Reflect, box_reflect, entity_map};

use crate::error::RustFnError;

use super::invoke::{parse_invoke_code, resolve_invoke};
use super::registry::FnRegistry;

/// The rust-fn kernel backend over a shared [`FnRegistry`].
pub struct RustFnKernel {
    parser: ComrakParser,
    registry: Arc<FnRegistry>,
    execution_count: i64,
    interrupted: bool,
    shutdowns: Vec<bool>,
}

impl RustFnKernel {
    /// A kernel using `registry` when given, else a fresh internal one.
    pub fn new(registry: Option<Arc<FnRegistry>>) -> Self {
        RustFnKernel {
            parser: ComrakParser::new(),
            registry: registry.unwrap_or_else(|| Arc::new(FnRegistry::new())),
            execution_count: 0,
            interrupted: false,
            shutdowns: Vec::new(),
        }
    }

    /// The shared registry — so a program can manage it externally
    /// (register / remove / merge), even when the kernel default-initialized
    /// an internal one.
    pub fn registry(&self) -> &Arc<FnRegistry> {
        &self.registry
    }

    /// Direct in-process invocation: resolves `args` and calls the registered
    /// fn, returning the RAW reflect value (no protocol message wrapping).
    pub fn invoke(&self, fn_name: &str, args: &EntityMap) -> Result<Box<dyn Reflect>, RustFnError> {
        self.registry.call(fn_name, args)
    }

    /// The current execution count.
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

    /// Handles one `execute_request`: parse cell -> invoke snippet -> resolve
    /// args -> call fn -> wrap the outcome into protocol messages.
    fn execute(
        &mut self,
        request: &Message,
        ctx: &ExecutionContext,
    ) -> Result<KernelReply, ServerError> {
        let _ = ctx;
        let content = request
            .envelope
            .content
            .reflect_as_any()
            .downcast_ref::<EntityMap>()
            .ok_or_else(|| ServerError::InvalidRequest {
                message: "execute_request content is not a map".to_string(),
            })?;
        let exec = parse_execute_request(content)?;

        // parse + resolve + call; any failure becomes an in-band error outcome
        let result: Result<Box<dyn Reflect>, RustFnError> = (|| {
            let spec = parse_invoke_code(&self.parser, &exec.code)?;
            let (fn_name, args) = resolve_invoke(&spec, &self.registry)?;
            self.registry.call(&fn_name, &args)
        })();

        self.execution_count += 1;
        self.interrupted = false;
        let count = self.execution_count;

        let mut broadcasts = Vec::new();
        let status = match &result {
            Ok(value) => {
                if !exec.silent {
                    broadcasts.push(Message {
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
                    });
                }
                "ok"
            }
            Err(err) => {
                if !exec.silent {
                    broadcasts.push(Message {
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
                    });
                }
                "error"
            }
        };
        let reply = Message {
            envelope: reply_envelope(
                &request.envelope,
                msg::EXECUTE_REPLY,
                box_reflect(entity_map! {
                    "status" => status.to_string(),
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
}

impl KernelBackend for RustFnKernel {
    fn info(&self) -> KernelInfo {
        KernelInfo {
            protocol_version: dyn_rt_jupyter_protocol::domain::PROTOCOL_VERSION.to_string(),
            implementation: "rust-fn-kernel".to_string(),
            language_info: LanguageInfo {
                name: "rust".to_string(),
                version: env!("CARGO_PKG_VERSION").to_string(),
                mimetype: "text/rust".to_string(),
                file_extension: ".rs".to_string(),
            },
            banner: format!(
                "rust-fn-kernel: {} registered fn(s): {:?}",
                self.registry.len(),
                self.registry.names()
            ),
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
