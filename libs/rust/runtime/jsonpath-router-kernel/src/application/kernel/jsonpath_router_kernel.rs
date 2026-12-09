//! The jsonpath-router-kernel itself (ADR 0018/0019): a MIDDLEWARE
//! `KernelBackend` that never executes cells. On `execute_request` it finds the
//! lookup directive (the router has already stamped it and forwarded the cell
//! here), resolves its JSONPath `key` against the shared `LookupRegistry`,
//! injects the resolved directive as a new un-stamped fence, re-renders the
//! cell, and routes the whole message back to the `dynrt` router through the
//! `KernelRouter` port. The downstream reply is returned unchanged.

use std::sync::{Arc, Mutex};

use dyn_rt_comrak_markdown::adapters::comrak::ComrakParser;
use dyn_rt_comrak_markdown::application::parse;
use dyn_rt_comrak_markdown::domain::{Arena, AstNode};
use dyn_rt_jupyter_protocol::application::{parse_execute_request, reply_envelope};
use dyn_rt_jupyter_protocol::domain::{Channel, Message, exec, msg};
use dyn_rt_jupyter_server::domain::server::{
    ExecutionContext, KernelBackend, KernelInfo, KernelReply, LanguageInfo,
};
use dyn_rt_jupyter_server::error::ServerError;
use dyn_rt_md_directive::application::extract;
use dyn_rt_md_uri_router_kernel::application::kernel::KERNEL_SPEC_NAME;
use dyn_rt_md_uri_router_kernel::domain::kernel::KernelRouter;
use dyn_rt_reflect::{EntityMap, Reflect, box_reflect, entity_map};

use crate::error::JsonPathRouterError;

use super::lookup::{find_lookup_directive, inject_directive, is_lookup, resolve_lookup};
use super::registry::LookupRegistry;

/// The jsonpath-router middleware kernel: resolves lookup directives and sends
/// the cell back to the `dynrt` router with the resolved directive injected.
pub struct JsonPathRouterKernel {
    parser: ComrakParser,
    registry: LookupRegistry,
    router: Arc<Mutex<Option<Arc<dyn KernelRouter>>>>,
    execution_count: i64,
    interrupted: bool,
    shutdowns: Vec<bool>,
}

impl JsonPathRouterKernel {
    /// `router` may be wired later via [`Self::set_router`] (after the server is
    /// composed); `registry` is shared by `Clone`/Arc across instances.
    pub fn new(registry: LookupRegistry, router: Option<Arc<dyn KernelRouter>>) -> Self {
        Self::with_shared_router(registry, Arc::new(Mutex::new(router)))
    }

    /// Shares the router slot with the provisioner: `wire_router` sets it once
    /// and every launched kernel sees it.
    pub fn with_shared_router(
        registry: LookupRegistry,
        router: Arc<Mutex<Option<Arc<dyn KernelRouter>>>>,
    ) -> Self {
        JsonPathRouterKernel {
            parser: ComrakParser::new(),
            registry,
            router,
            execution_count: 0,
            interrupted: false,
            shutdowns: Vec::new(),
        }
    }

    /// The shared lookup registry (register/remove/names through it).
    pub fn registry(&self) -> &LookupRegistry {
        &self.registry
    }

    /// Wires the router used to send resolved cells back to `dynrt`.
    pub fn set_router(&self, router: Arc<dyn KernelRouter>) {
        *self.router.lock().expect("router lock") = Some(router);
    }

    fn router(&self) -> Result<Arc<dyn KernelRouter>, JsonPathRouterError> {
        self.router
            .lock()
            .expect("router lock")
            .clone()
            .ok_or(JsonPathRouterError::NoRouter)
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

    /// Handles one execute_request: resolve the lookup directive, inject the
    /// resolved directive, and route the cell back to the `dynrt` router.
    fn execute(
        &mut self,
        request: &Message,
        ctx: &ExecutionContext,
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

        self.execution_count += 1;
        self.interrupted = false;

        let result: Result<KernelReply, JsonPathRouterError> = (|| {
            let set = extract(&exec.code)?;
            let lookup =
                find_lookup_directive(&set).ok_or_else(|| JsonPathRouterError::LookupParse {
                    message: "no dynrt://jsonpath-router-kernel/lookup directive in cell"
                        .to_string(),
                })?;
            if !is_lookup(lookup) {
                return Err(JsonPathRouterError::LookupParse {
                    message: format!(
                        "unknown op path {} under dynrt://{}/",
                        lookup.uri.path.to_uri_string(),
                        crate::domain::kernel::KERNEL_AUTHORITY
                    ),
                });
            }
            let resolved = resolve_lookup(lookup, &self.registry)?;

            // inject the resolved directive after the lookup fence and re-render
            let arena: Arena<AstNode> = Arena::new();
            let root = parse(&self.parser, &arena, &exec.code).map_err(|err| {
                JsonPathRouterError::Markdown {
                    message: err.to_string(),
                }
            })?;
            inject_directive(&arena, root, lookup, &resolved)?;
            let new_code = dyn_rt_comrak_markdown::application::render(&self.parser, &arena, root)
                .map_err(|err| JsonPathRouterError::Markdown {
                    message: err.to_string(),
                })?;

            // forward the original message with the new code back to the router
            let mut forwarded = request.clone();
            if let Some(map) = forwarded
                .envelope
                .content
                .reflect_as_any()
                .downcast_ref::<EntityMap>()
            {
                let mut new_content = map.clone();
                new_content.insert(exec::CODE, box_reflect(new_code));
                forwarded.envelope.content = box_reflect(new_content);
            }
            let router = self.router()?;
            router
                .route(KERNEL_SPEC_NAME, forwarded, ctx)
                .map_err(|err| JsonPathRouterError::Adapter(err.to_string().into()))
        })();

        match result {
            Ok(reply) => Ok(reply),
            Err(err) => {
                // in-band error outcome, like a leaf would produce
                let mut broadcasts = Vec::new();
                if !exec.silent {
                    broadcasts.push(Message {
                        envelope: reply_envelope(
                            &request.envelope,
                            msg::ERROR,
                            box_reflect(entity_map! {
                                "ename" => "JsonPathRouterError".to_string(),
                                "evalue" => err.to_string(),
                                "traceback" => Vec::<String>::new(),
                            }),
                        ),
                        channel: Channel::Iopub,
                    });
                }
                Ok(KernelReply {
                    reply: Some(Message {
                        envelope: reply_envelope(
                            &request.envelope,
                            msg::EXECUTE_REPLY,
                            box_reflect(entity_map! {
                                "status" => "error".to_string(),
                                "execution_count" => self.execution_count,
                                "user_expressions" => EntityMap::new(),
                            }),
                        ),
                        channel: Channel::Shell,
                    }),
                    broadcasts,
                })
            }
        }
    }
}

impl KernelBackend for JsonPathRouterKernel {
    fn info(&self) -> KernelInfo {
        KernelInfo {
            protocol_version: dyn_rt_jupyter_protocol::domain::PROTOCOL_VERSION.to_string(),
            implementation: "jsonpath-router-kernel".to_string(),
            language_info: LanguageInfo {
                name: "markdown".to_string(),
                version: "dyn-rt".to_string(),
                mimetype: "text/markdown".to_string(),
                file_extension: ".md".to_string(),
            },
            banner: "jsonpath-router-kernel: resolve dynrt://jsonpath-router-kernel/lookup keys and re-route".to_string(),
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
                message: format!("jsonpath-router-kernel does not handle msg_type: {other}"),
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
