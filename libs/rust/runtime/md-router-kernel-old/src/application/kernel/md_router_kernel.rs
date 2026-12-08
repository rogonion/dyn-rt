//! The md router kernel itself (ADR 0018): a PURE PROXY [`KernelBackend`] whose
//! language is markdown. For each `execute_request` it parses the code string
//! with comrak-markdown, processes ONLY the first `dynrt.md-router-kernel.config`
//! snippet (a kernelspec-shaped kernel request), resolves it against the
//! kernelspecs the server offers (exact name, then tags, then capabilities),
//! and forwards the ORIGINAL request message to that kernel through the
//! [`KernelRouter`]. The downstream kernel is an ordinary server kernel — it
//! receives the untouched message (the full markdown code) and its
//! `KernelReply` is passed straight back. The md router kernel never interprets the
//! cell's instruction content.

use std::sync::Arc;

use dyn_rt_comrak_markdown::adapters::comrak::ComrakParser;
use dyn_rt_jupyter_protocol::application::{parse_execute_request, reply_envelope};
use dyn_rt_jupyter_protocol::domain::{Channel, Message, msg};
use dyn_rt_jupyter_server::domain::server::{
    ExecutionContext, KernelBackend, KernelInfo, KernelReply, LanguageInfo,
};
use dyn_rt_jupyter_server::error::ServerError;
use dyn_rt_reflect::{EntityMap, Reflect, box_reflect, entity_map};

use crate::domain::kernel::{
    DirectiveKernelRequest, KernelRouter, PROXY_CHAIN_KEY, PROXY_STAMP_KEY,
};
use crate::error::MdRouterKernelError;

use super::directives::{extract_cell, kernel_request_of, parse_kernel_config, select_spec};

/// The kernel-spec name the md router kernel answers to. Routing a cell to this name
/// is refused (it would recurse into the proxy itself).
pub const KERNEL_SPEC_NAME: &str = "dynrt";

/// The dyn-rt md router kernel: a proxy over a server-side [`KernelRouter`].
pub struct MdRouterKernel {
    parser: ComrakParser,
    router: Arc<dyn KernelRouter>,
    default_kernel: Option<String>,
    instance_id: String,
    execution_count: i64,
    interrupted: bool,
    shutdowns: Vec<bool>,
}

impl MdRouterKernel {
    /// A proxying md router kernel. `default_kernel` is the spec used for cells
    /// without a `dynrt.md-router-kernel.config` snippet.
    pub fn new(router: Arc<dyn KernelRouter>, default_kernel: Option<String>) -> Self {
        MdRouterKernel {
            parser: ComrakParser::new(),
            router,
            default_kernel,
            instance_id: dyn_rt_jupyter_protocol::application::new_msg_id(),
            execution_count: 0,
            interrupted: false,
            shutdowns: Vec::new(),
        }
    }

    /// This proxy instance's id (used in the proxy stamp).
    pub fn instance_id(&self) -> &str {
        &self.instance_id
    }

    /// The current execution count (number of `execute_request`s proxied).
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

    /// Resolves the cell's kernel request to a kernelspec name: exact name,
    /// then tags, then capabilities against the server's specs; falls back to
    /// the configured default kernel. Refuses to route to the md router kernel's own
    /// spec (recursion guard).
    fn resolve_target(&self, request: &DirectiveKernelRequest) -> Result<String, ServerError> {
        // recursion guard first: naming the md router kernel's own spec is refused
        // outright, whether or not the server lists it
        if request.name.as_deref() == Some(KERNEL_SPEC_NAME) {
            return Err(ServerError::Kernel {
                message: MdRouterKernelError::SelfRoute {
                    name: KERNEL_SPEC_NAME.to_string(),
                }
                .to_string(),
            });
        }
        let specs = self.router.list_specs()?;
        if let Some(name) = select_spec(&specs, request) {
            if name == KERNEL_SPEC_NAME {
                return Err(ServerError::Kernel {
                    message: MdRouterKernelError::SelfRoute { name: name.clone() }.to_string(),
                });
            }
            return Ok(name);
        }
        if let Some(default) = &self.default_kernel {
            if default == KERNEL_SPEC_NAME {
                return Err(ServerError::Kernel {
                    message: MdRouterKernelError::SelfRoute {
                        name: default.clone(),
                    }
                    .to_string(),
                });
            }
            return Ok(default.clone());
        }
        Err(ServerError::Kernel {
            message: MdRouterKernelError::NoMatchingKernel {
                message: format!(
                    "name={:?} tags={:?} capabilities={:?}",
                    request.name, request.tags, request.capabilities
                ),
            }
            .to_string(),
        })
    }

    /// Handles one `execute_request` by proxying: parse the first kernel-config
    /// snippet, resolve the target kernelspec, forward the original message.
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

        // loop guard: this instance must not already be in the proxy chain
        // (allows multi-hop router->router->kernel chains, kills loops,
        // in-process or distributed)
        let chain: Vec<String> = request
            .envelope
            .metadata
            .get(PROXY_CHAIN_KEY)
            .and_then(dyn_rt_reflect::as_sequence)
            .map(|seq| {
                seq.reflect_iter()
                    .filter_map(|item| item.reflect_scalar_string())
                    .collect()
            })
            .unwrap_or_default();
        if chain.iter().any(|id| id == &self.instance_id) {
            return Err(ServerError::Kernel {
                message: MdRouterKernelError::AlreadyProxied {
                    by: self.instance_id.clone(),
                }
                .to_string(),
            });
        }

        let cell = extract_cell(&self.parser, &exec.code).map_err(|err| ServerError::Kernel {
            message: err.to_string(),
        })?;
        let target = match &cell.kernel_request {
            Some(raw_request) => {
                let config = parse_kernel_config(&raw_request.format, &raw_request.raw)
                    .map_err(|err| ServerError::Kernel {
                        message: err.to_string(),
                    })?;
                let parsed =
                    kernel_request_of(&*config, &raw_request.format, &raw_request.raw)
                        .map_err(|err| ServerError::Kernel {
                            message: err.to_string(),
                        })?;
                self.resolve_target(&parsed)?
            }
            None => match &self.default_kernel {
                Some(default) => {
                    if default == KERNEL_SPEC_NAME {
                        return Err(ServerError::Kernel {
                            message: MdRouterKernelError::SelfRoute {
                                name: default.clone(),
                            }
                            .to_string(),
                        });
                    }
                    default.clone()
                }
                None => {
                    return Err(ServerError::Kernel {
                        message: MdRouterKernelError::NoMatchingKernel {
                            message: "cell has no dynrt.md-router-kernel.config snippet and no default kernel is configured".to_string(),
                        }
                        .to_string(),
                    })
                }
            },
        };

        self.execution_count += 1;
        self.interrupted = false;
        // pure pass-through: the downstream kernel gets the original message
        // (full markdown code included) STAMPED with this instance's id, and
        // its reply comes back unchanged
        let mut forwarded = request.clone();
        forwarded
            .envelope
            .metadata
            .insert(PROXY_STAMP_KEY, box_reflect(self.instance_id.clone()));
        let mut chain: Vec<String> = forwarded
            .envelope
            .metadata
            .get(PROXY_CHAIN_KEY)
            .and_then(dyn_rt_reflect::as_sequence)
            .map(|seq| {
                seq.reflect_iter()
                    .filter_map(|item| item.reflect_scalar_string())
                    .collect()
            })
            .unwrap_or_default();
        chain.push(self.instance_id.clone());
        forwarded
            .envelope
            .metadata
            .insert(PROXY_CHAIN_KEY, box_reflect(chain));
        let mut reply = self.router.route(&target, forwarded, ctx)?;
        if exec.silent {
            reply.broadcasts.clear();
        }
        Ok(reply)
    }
}

impl KernelBackend for MdRouterKernel {
    fn info(&self) -> KernelInfo {
        KernelInfo {
            protocol_version: dyn_rt_jupyter_protocol::domain::PROTOCOL_VERSION.to_string(),
            implementation: "dyn-rt-md-router-kernel-old".to_string(),
            language_info: LanguageInfo {
                name: "markdown".to_string(),
                version: env!("CARGO_PKG_VERSION").to_string(),
                mimetype: "text/markdown".to_string(),
                file_extension: ".md".to_string(),
            },
            banner: "dyn-rt md-router-kernel: proxies code cells to server kernels via the first dynrt.md-router-kernel.config snippet"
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
                let content = entity_map! {
                    "restart" => restart,
                };
                Ok(KernelReply {
                    reply: Some(Message {
                        envelope: reply_envelope(
                            &request.envelope,
                            msg::SHUTDOWN_REPLY,
                            box_reflect(content),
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
                message: format!("md-router-kernel does not handle msg_type: {other}"),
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
