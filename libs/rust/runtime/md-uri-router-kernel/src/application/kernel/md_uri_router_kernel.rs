//! The md-uri-router-kernel itself (ADR 0018): a PURE PROXY [`KernelBackend`]
//! whose language is markdown. For each `execute_request` it parses the code
//! string, takes the FIRST UN-STAMPED directive (uri + format token are the
//! kernel config), resolves it against the [`UriKernelRegistry`], stamps that
//! directive in-band (html-comment boundary + pure-URI stamp directive with
//! the proxy chain), re-renders the whole cell to markdown, caches the parsed
//! directives in the envelope metadata, and forwards the original message
//! (with the stamped code) to the target kernel through the [`KernelRouter`]
//! port. When the cell comes back, the next un-stamped directive is routed;
//! only when ALL directives are stamped is there nothing left to route.

use std::sync::Arc;

use dyn_rt_comrak_markdown::adapters::comrak::ComrakParser;
use dyn_rt_comrak_markdown::domain::{Arena, AstNode};
use dyn_rt_jupyter_protocol::application::{parse_execute_request, reply_envelope};
use dyn_rt_jupyter_protocol::domain::{Channel, Message, exec, msg};
use dyn_rt_jupyter_server::domain::server::{
    ExecutionContext, KernelBackend, KernelInfo, KernelReply, LanguageInfo,
};
use dyn_rt_jupyter_server::error::ServerError;
use dyn_rt_md_directive::application::{DirectiveCollector, Directives};
use dyn_rt_reflect::{EntityMap, Reflect, box_reflect, entity_map};

use crate::domain::kernel::{KernelRouter, UriKernelRegistry};
use crate::error::MdUriRouterKernelError;

use super::directives::{
    first_unstamped, insert_stamp, render_cell, stamp_chains, stamp_directive,
};

/// The kernel-spec name the md-uri-router-kernel answers to. Routing a cell to
/// this name is refused (it would recurse into the proxy itself).
pub const KERNEL_SPEC_NAME: &str = "dynrt";

/// The dyn-rt URI router kernel: a proxy over a server-side [`KernelRouter`]
/// with a [`UriKernelRegistry`] for pattern → kernel resolution.
pub struct MdUriRouterKernel {
    parser: ComrakParser,
    router: Arc<dyn KernelRouter>,
    registry: Arc<dyn UriKernelRegistry>,
    instance_id: String,
    execution_count: i64,
    interrupted: bool,
    shutdowns: Vec<bool>,
}

impl MdUriRouterKernel {
    /// A proxying router kernel with the given registry (use
    /// [`PatternUriKernelRegistry::new`](super::pattern_uri_kernel_registry::PatternUriKernelRegistry::new)
    /// for the default, or supply your own `Arc<dyn UriKernelRegistry>`).
    pub fn new(router: Arc<dyn KernelRouter>, registry: Arc<dyn UriKernelRegistry>) -> Self {
        MdUriRouterKernel {
            parser: ComrakParser::new(),
            router,
            registry,
            instance_id: dyn_rt_jupyter_protocol::application::new_msg_id(),
            execution_count: 0,
            interrupted: false,
            shutdowns: Vec::new(),
        }
    }

    /// The kernel's registry (shared `Arc` — register entries directly through
    /// it, or replace it wholesale with [`Self::set_registry`]).
    pub fn registry(&self) -> Arc<dyn UriKernelRegistry> {
        self.registry.clone()
    }

    /// Overrides the registry (e.g. a custom [`UriKernelRegistry`] impl).
    pub fn set_registry(&mut self, registry: Arc<dyn UriKernelRegistry>) {
        self.registry = registry;
    }

    /// This proxy instance's id (used in the stamp chain).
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

    /// Handles one `execute_request` by proxying: parse the cell, route the
    /// first un-stamped directive, stamp it, forward the original message.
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

        let instance_id = self.instance_id.clone();
        let registry = self.registry.clone();

        // parse the cell once; the arena stays alive for the stamp insertion
        let arena: Arena<AstNode> = Arena::new();
        let mut collector = DirectiveCollector::default();
        let root = dyn_rt_comrak_markdown::application::parse_with(
            &self.parser,
            &arena,
            &exec.code,
            &mut [&mut collector],
        )
        .map_err(|err| ServerError::Kernel {
            message: err.to_string(),
        })?;
        let set = Directives::from_directives(collector.directives);

        // the routing target: the first UN-stamped directive. When the cell
        // comes back (multi-hop), that is the NEXT directive; only when ALL
        // directives are stamped is there nothing left to route — which is
        // also the loop guard (every hop stamps one directive, so a cycle
        // terminates in an error instead of looping).
        let first = match first_unstamped(&set) {
            Some(directive) => directive.clone(),
            None => {
                return Err(ServerError::Kernel {
                    message: MdUriRouterKernelError::NoMatchingKernel {
                        message: if set.is_empty() {
                            "cell has no directives to route on".to_string()
                        } else {
                            "all directives are already stamped; nothing left to route".to_string()
                        },
                    }
                    .to_string(),
                });
            }
        };

        // resolve the kernel through the registry
        let target = match registry.find(&first.uri, &first.format) {
            Some(kernel) if kernel == KERNEL_SPEC_NAME => {
                return Err(ServerError::Kernel {
                    message: MdUriRouterKernelError::SelfRoute { name: kernel }.to_string(),
                });
            }
            Some(kernel) => kernel,
            None => {
                return Err(ServerError::Kernel {
                    message: MdUriRouterKernelError::NoMatchingKernel {
                        message: format!(
                            "no registry entry matches uri {} format {}",
                            first.uri.to_uri_string(),
                            first.format
                        ),
                    }
                    .to_string(),
                });
            }
        };

        // stamp the routed directive: chain = latest chain + this instance
        let mut chain = stamp_chains(&set).pop().unwrap_or_default();
        chain.push(instance_id.clone());
        let stamp = stamp_directive(&chain, &first.uri);
        insert_stamp(&arena, root, &first, &stamp).map_err(|err| ServerError::Kernel {
            message: err.to_string(),
        })?;
        let new_code =
            render_cell(&self.parser, &arena, root).map_err(|err| ServerError::Kernel {
                message: err.to_string(),
            })?;

        self.execution_count += 1;
        self.interrupted = false;

        // forward the ORIGINAL message with the stamped code; the parsed
        // directives are cached in the envelope metadata for downstream kernels
        let mut forwarded = request.clone();
        if let Some(map) = forwarded
            .envelope
            .content
            .reflect_as_any()
            .downcast_ref::<EntityMap>()
        {
            let mut new_content = map.clone();
            new_content.insert(exec::CODE, box_reflect(new_code.clone()));
            forwarded.envelope.content = box_reflect(new_content);
        }
        #[cfg(feature = "serde-json")]
        {
            // the cache must describe the FORWARDED (stamped) cell, so re-extract
            // from the rendered code rather than caching the pre-stamp parse
            let forwarded_set =
                super::directives::extract_cell(&self.parser, &new_code).map_err(|err| {
                    ServerError::Kernel {
                        message: err.to_string(),
                    }
                })?;
            crate::adapters::envelope_cache::cache_directives(
                &mut forwarded.envelope.metadata,
                &forwarded_set,
            )
            .map_err(|err| ServerError::Kernel {
                message: err.to_string(),
            })?;
        }

        let mut reply = self.router.route(&target, forwarded, ctx)?;
        if exec.silent {
            reply.broadcasts.clear();
        }
        Ok(reply)
    }
}

impl KernelBackend for MdUriRouterKernel {
    fn info(&self) -> KernelInfo {
        KernelInfo {
            protocol_version: dyn_rt_jupyter_protocol::domain::PROTOCOL_VERSION.to_string(),
            implementation: "dyn-rt-md-uri-router-kernel".to_string(),
            language_info: LanguageInfo {
                name: "markdown".to_string(),
                version: env!("CARGO_PKG_VERSION").to_string(),
                mimetype: "text/markdown".to_string(),
                file_extension: ".md".to_string(),
            },
            banner: "dyn-rt md-uri-router-kernel: routes the first un-stamped URI-tagged directive of each cell to a registered kernel"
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
                message: format!("md-uri-router-kernel does not handle msg_type: {other}"),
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
