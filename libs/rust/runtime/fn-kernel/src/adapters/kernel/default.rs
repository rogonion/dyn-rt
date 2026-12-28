//! The DEFAULT [`FnKernel`] adapter (ADR 0024): the fn leaf kernel — a
//! `KernelBackend` over a shared `Arc<dyn FnRegistry>` + [`FnContext`]. The
//! execute flow is the composite port's default `execute_cell`; this adapter
//! adds the concrete registry default, the bookkeeping counters, and the
//! `KernelBackend` glue (info / handle / interrupt / shutdown).

use async_trait::async_trait;
use std::sync::Arc;

use dyn_rt_jupyter_protocol::application::reply_envelope;
use dyn_rt_jupyter_protocol::domain::{Channel, Message, msg};
use dyn_rt_jupyter_server::domain::server::{
    ExecutionContext, KernelBackend, KernelInfo, KernelReply, LanguageInfo,
};
use dyn_rt_jupyter_server::error::ServerError;
use dyn_rt_reflect::{EntityMap, Reflect, box_reflect, entity_map};

use crate::adapters::registry::DefaultFnRegistry;
use crate::domain::ctx::FnContext;
use crate::domain::kernel::{FnKernel, FnRegistry};
use crate::error::FnKernelError;

/// The default fn-kernel: executes registered fns + ctx ops named by
/// `dynrt://fn-kernel/*` directives in the code cell.
pub struct DefaultFnKernel {
    registry: Arc<dyn FnRegistry>,
    ctx: FnContext,
    execution_count: i64,
    interrupted: bool,
    shutdowns: Vec<bool>,
}

impl DefaultFnKernel {
    /// `None` registry/ctx -> fresh internal ones (manage them via
    /// [`FnKernel::registry`] / [`FnKernel::ctx`]); pass shared ones to share
    /// state across kernel instances.
    pub fn new(registry: Option<Arc<dyn FnRegistry>>, ctx: Option<FnContext>) -> Self {
        DefaultFnKernel {
            registry: registry.unwrap_or_else(|| Arc::new(DefaultFnRegistry::new())),
            ctx: ctx.unwrap_or_default(),
            execution_count: 0,
            interrupted: false,
            shutdowns: Vec::new(),
        }
    }

    /// The shared registry as a cloneable handle (register/remove/merge
    /// through it).
    pub fn registry_handle(&self) -> Arc<dyn FnRegistry> {
        self.registry.clone()
    }

    /// The shared session context as a cloneable handle (read-write).
    pub fn ctx_handle(&self) -> FnContext {
        self.ctx.clone()
    }

    /// Direct in-process call: the real native value, no wire involved.
    pub fn invoke(
        &self,
        fn_name: &str,
        args: &EntityMap,
    ) -> Result<Box<dyn Reflect>, FnKernelError> {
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
}

impl FnKernel for DefaultFnKernel {
    fn registry(&self) -> &Arc<dyn FnRegistry> {
        &self.registry
    }

    fn ctx(&self) -> &FnContext {
        &self.ctx
    }
}

#[async_trait(?Send)]
impl KernelBackend for DefaultFnKernel {
    fn info(&self) -> KernelInfo {
        KernelInfo {
            protocol_version: dyn_rt_jupyter_protocol::domain::PROTOCOL_VERSION.to_string(),
            implementation: "fn-kernel".to_string(),
            language_info: LanguageInfo {
                name: "rust".to_string(),
                version: "dyn-rt".to_string(),
                mimetype: "text/plain".to_string(),
                file_extension: ".rs".to_string(),
            },
            banner: "fn-kernel: execute registered fns via dynrt://fn-kernel/invoke".to_string(),
        }
    }

    async fn handle(
        &mut self,
        request: &Message,
        ctx: &ExecutionContext,
    ) -> Result<KernelReply, ServerError> {
        match request.envelope.header.msg_type.as_str() {
            msg::EXECUTE_REQUEST => {
                self.execution_count += 1;
                self.interrupted = false;
                let count = self.execution_count;
                self.execute_cell(request, ctx, count)
            }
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
                message: format!("fn-kernel does not handle msg_type: {other}"),
            }),
        }
    }

    async fn interrupt(&mut self) -> Result<(), ServerError> {
        self.interrupted = true;
        Ok(())
    }

    async fn shutdown(&mut self, restart: bool) -> Result<(), ServerError> {
        self.shutdowns.push(restart);
        Ok(())
    }
}
