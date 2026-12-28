//! The DEFAULT [`UriRouterKernel`] adapter (ADR 0024): a pure proxy
//! [`KernelBackend`] whose language is markdown. For each `execute_request`
//! the composite port's default `route_cell` flow parses the code string,
//! takes the FIRST UN-STAMPED directive (uri + format token are the kernel
//! config), resolves it against the [`UriKernelRegistry`], stamps that directive
//! in-band (html-comment boundary + pure-URI stamp directive with the proxy
//! chain), re-renders the whole cell, and forwards the original message (with
//! the stamped code) to the target kernel through the [`KernelRouter`] port.
//! When the cell comes back, the next un-stamped directive is routed; only when
//! ALL directives are stamped is there nothing left to route.
//!
//! This adapter only adds the concrete parser, the bookkeeping counters, and
//! the `on_forwarded` hook that writes the `dynrt.directives` envelope cache
//! (feature `serde-json` — serde_json stays in adapters, ADR 0002).

use async_trait::async_trait;
use std::sync::Arc;

use dyn_rt_comrak_markdown::adapters::comrak::ComrakParser;
use dyn_rt_comrak_markdown::domain::MarkdownParser;
use dyn_rt_jupyter_protocol::application::reply_envelope;
use dyn_rt_jupyter_protocol::domain::{Channel, Message, msg};
use dyn_rt_jupyter_server::domain::server::{
    ExecutionContext, KernelBackend, KernelInfo, KernelReply, LanguageInfo,
};
use dyn_rt_jupyter_server::error::ServerError;
use dyn_rt_reflect::{EntityMap, Reflect, box_reflect, entity_map};

use crate::domain::directives::extract_cell;
use crate::domain::kernel::{KernelRouter, UriKernelRegistry, UriRouterKernel};

/// The default md-uri-router-kernel: a proxy over a server-side [`KernelRouter`]
/// with a [`UriKernelRegistry`] for pattern → kernel resolution.
pub struct DefaultMdUriRouterKernel {
    parser: ComrakParser,
    router: Arc<dyn KernelRouter>,
    registry: Arc<dyn UriKernelRegistry>,
    instance_id: String,
    execution_count: i64,
    interrupted: bool,
    shutdowns: Vec<bool>,
}

impl DefaultMdUriRouterKernel {
    /// A proxying router kernel with the given registry (use
    /// [`PatternUriKernelRegistry::new`](super::pattern_registry::PatternUriKernelRegistry::new)
    /// for the default, or supply your own `Arc<dyn UriKernelRegistry>`).
    pub fn new(router: Arc<dyn KernelRouter>, registry: Arc<dyn UriKernelRegistry>) -> Self {
        DefaultMdUriRouterKernel {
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
    pub fn registry_handle(&self) -> Arc<dyn UriKernelRegistry> {
        self.registry.clone()
    }

    /// Overrides the registry (e.g. a custom [`UriKernelRegistry`] impl).
    pub fn set_registry(&mut self, registry: Arc<dyn UriKernelRegistry>) {
        self.registry = registry;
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
}

#[async_trait(?Send)]
impl UriRouterKernel for DefaultMdUriRouterKernel {
    fn router(&self) -> &Arc<dyn KernelRouter> {
        &self.router
    }

    fn registry(&self) -> &Arc<dyn UriKernelRegistry> {
        &self.registry
    }

    fn instance_id(&self) -> &str {
        &self.instance_id
    }

    fn parser(&self) -> &dyn MarkdownParser {
        &self.parser
    }

    #[cfg(feature = "serde-json")]
    fn on_forwarded(
        &mut self,
        forwarded: &mut Message,
        stamped_code: &str,
    ) -> Result<(), ServerError> {
        // the cache must describe the FORWARDED (stamped) cell, so re-extract
        // from the rendered code rather than caching the pre-stamp parse
        let forwarded_set =
            extract_cell(self.parser(), stamped_code).map_err(|err| ServerError::Kernel {
                message: err.to_string(),
            })?;
        crate::adapters::envelope_cache::cache_directives(
            &mut forwarded.envelope.metadata,
            &forwarded_set,
        )
        .map_err(|err| ServerError::Kernel {
            message: err.to_string(),
        })
    }
}

#[async_trait(?Send)]
impl KernelBackend for DefaultMdUriRouterKernel {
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

    async fn handle(
        &mut self,
        request: &Message,
        ctx: &ExecutionContext,
    ) -> Result<KernelReply, ServerError> {
        match request.envelope.header.msg_type.as_str() {
            msg::EXECUTE_REQUEST => {
                let reply = self.route_cell(request, ctx).await?;
                self.execution_count += 1;
                self.interrupted = false;
                Ok(reply)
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

    async fn interrupt(&mut self) -> Result<(), ServerError> {
        self.interrupted = true;
        Ok(())
    }

    async fn shutdown(&mut self, restart: bool) -> Result<(), ServerError> {
        self.shutdowns.push(restart);
        Ok(())
    }
}
