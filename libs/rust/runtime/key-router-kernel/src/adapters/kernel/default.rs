//! The DEFAULT [`KeyRouterKernel`] adapter (ADR 0024): the key-router middleware
//! itself. The resolve flow is the composite port's default `resolve_cell`
//! (find lookup directive -> resolve via registry -> inject -> re-render ->
//! route back to `dynrt`); this adapter adds the concrete parser, the shared
//! router slot, the bookkeeping counters, and the `KernelBackend` glue.

use async_trait::async_trait;
use std::sync::{Arc, Mutex};

use dyn_rt_comrak_markdown::adapters::comrak::ComrakParser;
use dyn_rt_comrak_markdown::domain::MarkdownParser;
use dyn_rt_jupyter_protocol::application::reply_envelope;
use dyn_rt_jupyter_protocol::domain::{Channel, Message, msg};
use dyn_rt_jupyter_server::domain::server::{
    ExecutionContext, KernelBackend, KernelInfo, KernelReply, LanguageInfo,
};
use dyn_rt_jupyter_server::error::ServerError;
use dyn_rt_md_uri_router_kernel::domain::kernel::KernelRouter;
use dyn_rt_reflect::{EntityMap, Reflect, box_reflect, entity_map};

use crate::domain::kernel::KeyRouterKernel;
use crate::domain::processor::LookupRegistry;

/// The default key-router middleware kernel: resolves lookup directives (any
/// key kind, via the named lookup processor) and sends the cell back to the
/// `dynrt` router with the resolved directive injected.
pub struct DefaultKeyRouterKernel {
    parser: ComrakParser,
    registry: Arc<dyn LookupRegistry>,
    router: Arc<Mutex<Option<Arc<dyn KernelRouter>>>>,
    execution_count: i64,
    interrupted: bool,
    shutdowns: Vec<bool>,
}

impl DefaultKeyRouterKernel {
    /// `router` may be wired later via [`Self::set_router`] (after the server is
    /// composed); `registry` is shared across instances.
    pub fn new(registry: Arc<dyn LookupRegistry>, router: Option<Arc<dyn KernelRouter>>) -> Self {
        Self::with_shared_router(registry, Arc::new(Mutex::new(router)))
    }

    /// Shares the router slot with the provisioner: `wire_router` sets it once
    /// and every launched kernel sees it.
    pub fn with_shared_router(
        registry: Arc<dyn LookupRegistry>,
        router: Arc<Mutex<Option<Arc<dyn KernelRouter>>>>,
    ) -> Self {
        DefaultKeyRouterKernel {
            parser: ComrakParser::new(),
            registry,
            router,
            execution_count: 0,
            interrupted: false,
            shutdowns: Vec::new(),
        }
    }

    /// The shared lookup registry as a cloneable handle (register/remove/names
    /// through it).
    pub fn registry_handle(&self) -> Arc<dyn LookupRegistry> {
        self.registry.clone()
    }

    /// Wires the router used to send resolved cells back to `dynrt`.
    pub fn set_router(&self, router: Arc<dyn KernelRouter>) {
        *self.router.lock().expect("router lock") = Some(router);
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

impl KeyRouterKernel for DefaultKeyRouterKernel {
    fn registry(&self) -> &Arc<dyn LookupRegistry> {
        &self.registry
    }

    fn router_slot(&self) -> &Arc<Mutex<Option<Arc<dyn KernelRouter>>>> {
        &self.router
    }

    fn parser(&self) -> &dyn MarkdownParser {
        &self.parser
    }
}

#[async_trait(?Send)]
impl KernelBackend for DefaultKeyRouterKernel {
    fn info(&self) -> KernelInfo {
        KernelInfo {
            protocol_version: dyn_rt_jupyter_protocol::domain::PROTOCOL_VERSION.to_string(),
            implementation: "key-router-kernel".to_string(),
            language_info: LanguageInfo {
                name: "markdown".to_string(),
                version: "dyn-rt".to_string(),
                mimetype: "text/markdown".to_string(),
                file_extension: ".md".to_string(),
            },
            banner: "key-router-kernel: resolve dynrt://key-router-kernel/lookup keys (any processor) and re-route".to_string(),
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
                self.resolve_cell(request, ctx).await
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
                message: format!("key-router-kernel does not handle msg_type: {other}"),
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
