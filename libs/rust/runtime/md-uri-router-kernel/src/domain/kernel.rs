//! md-uri-router-kernel domain, kernel subdomain (ADR 0018): the in-band stamp
//! address/boundaries, the envelope cache key, and the two ports —
//! [`UriKernelRegistry`] (pattern → kernel) and [`KernelRouter`] (kernel name →
//! downstream dispatch). ASYNC-FIRST (ADR 0025): `KernelRouter::route` and the
//! composite `route_cell` flow are async, so the downstream kernel may be local
//! OR remote — the router cannot tell.
//!
//! The GENERIC directive machinery (absolute-URI-tagged fenced blocks,
//! extraction) lives in `dyn-rt-md-directive`; pattern matching lives in
//! `dyn-rt-uri-matcher`. This crate adds the routing semantics on top:
//!
//! - there is NO kernel-config directive — the first un-stamped directive's
//!   absolute URI + format token ARE the kernel config;
//! - the router resolves that directive against the [`UriKernelRegistry`],
//!   stamps it in-band (html-comment boundary + pure-URI stamp directive
//!   carrying `?chain=<ids>&target=<stamped uri>`), re-renders the cell, and
//!   forwards the whole message downstream;
//! - when the cell comes back (e.g. the target is another router), the next
//!   un-stamped directive is routed — only when ALL directives are stamped is
//!   there nothing left to route.

use std::sync::{Arc, LazyLock};

use async_trait::async_trait;

use dyn_rt_comrak_markdown::domain::MarkdownParser;
use dyn_rt_jupyter_protocol::application::parse_execute_request;
use dyn_rt_jupyter_protocol::domain::{Message, exec};
use dyn_rt_jupyter_server::domain::server::{ExecutionContext, KernelBackend, KernelReply};
use dyn_rt_jupyter_server::error::ServerError;
use dyn_rt_md_directive::application::{DirectiveCollector, Directives};
use dyn_rt_reflect::{EntityMap, Reflect, box_reflect};
use dyn_rt_uri::domain::{Uri, UriReference};

use crate::domain::directives::{
    first_unstamped, insert_stamp, render_cell, stamp_chains, stamp_directive,
};
use crate::error::MdUriRouterKernelError;

/// The kernel-spec name the md-uri-router-kernel answers to. Routing a cell to
/// this name is refused (it would recurse into the proxy itself).
pub const KERNEL_SPEC_NAME: &str = "dynrt";

/// The absolute-URI address of the stamp directive the router inserts next to
/// the directive it routed: `dynrt://md-uri-router-kernel/proxied-by`. The
/// stamp is a pure-URI directive whose query carries `chain` (comma-separated
/// proxy instance ids, in hop order) and `target` (the stamped directive's
/// URI).
pub const STAMP_URI: &str = "dynrt://md-uri-router-kernel/proxied-by";

/// The parsed [`STAMP_URI`].
pub fn stamp_uri() -> &'static Uri {
    static STAMP: LazyLock<Uri> =
        LazyLock::new(|| match dyn_rt_uri::application::parse(STAMP_URI) {
            Ok(UriReference::Absolute(uri)) => uri,
            _ => panic!("STAMP_URI must be an absolute URI"),
        });
    &STAMP
}

/// The html comment opening a stamped section (placed right before the routed
/// directive's fence).
pub const STAMP_START_COMMENT: &str = "<!--dynrt-stamp-start-->";

/// The html comment closing a stamped section (placed right after the stamp
/// directive's fence).
pub const STAMP_END_COMMENT: &str = "<!--dynrt-stamp-end-->";

/// Envelope metadata key caching the cell's parsed directives as a JSON string
/// (`[{"uri":…,"format":…,"body":…}]`), written by the router so downstream
/// kernels need not re-parse the markdown. Uniform for in-process (EntityMap)
/// and wire (JSON metadata) transports.
pub const DIRECTIVES_CACHE_KEY: &str = "dynrt.directives";

/// PORT: the registry mapping (uri pattern, format) pairs to kernel spec
/// names. Override-able: the router holds an `Arc<dyn UriKernelRegistry>` and
/// exposes it, so a caller can swap in its own implementation; the default is
/// [`crate::adapters::kernel::PatternUriKernelRegistry`].
///
/// Registration declares dimensions: `uri_patterns` (strings parsed by
/// `dyn-rt-uri-matcher`) and/or `formats` (code-block type tokens). At least
/// one dimension is required. Matching an entry: within a dimension it is XOR
/// (any pattern matches / format membership); across dimensions it is AND
/// (when both are declared, both must match the SAME directive). Entries are
/// tried in registration order; the first match wins.
pub trait UriKernelRegistry {
    /// Registers `kernel` for the given uri patterns and/or formats.
    fn register(
        &self,
        uri_patterns: &[&str],
        formats: &[&str],
        kernel: &str,
    ) -> Result<(), MdUriRouterKernelError>;

    /// Convenience: register by a single uri pattern only.
    fn register_uri(&self, pattern: &str, kernel: &str) -> Result<(), MdUriRouterKernelError> {
        self.register(&[pattern], &[], kernel)
    }

    /// Convenience: register by a single format only.
    fn register_format(&self, format: &str, kernel: &str) -> Result<(), MdUriRouterKernelError> {
        self.register(&[], &[format], kernel)
    }

    /// Finds the kernel for a directive's absolute `uri` + `format` token.
    fn find(&self, uri: &Uri, format: &str) -> Option<String>;

    /// Number of registered entries.
    fn len(&self) -> usize;

    /// Whether the registry is empty.
    fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

/// PORT: the server-side kernel registry the router proxies into.
/// Implementation: [`crate::adapters::kernel::ServerKernelRouter`] over the
/// jupyter-server's `DefaultKernelManager` — so downstream kernels are ordinary
/// server kernels, addressed by kernelspec name and speaking the same
/// `KernelBackend` port as session-bound kernels.
#[async_trait(?Send)]
pub trait KernelRouter {
    /// Forwards one original client `message` to the running kernel of spec
    /// `kernel_name` (starting it if needed) and returns its reply. This is
    /// exactly the server's normal dispatch path — the downstream kernel
    /// cannot tell it was proxied.
    async fn route(
        &self,
        kernel_name: &str,
        message: Message,
        ctx: &ExecutionContext,
    ) -> Result<KernelReply, ServerError>;
}

/// PORT (composite, ADR 0024): what it means to BE a md-uri-router-kernel — a
/// middleware [`KernelBackend`] (ADR 0022: it stamps and routes, it never
/// executes) that routes each cell's first UN-stamped directive to another
/// kernel through a [`KernelRouter`], resolving the target with a
/// [`UriKernelRegistry`]. The role ports (`KernelRouter`, `UriKernelRegistry`,
/// `KernelBackend`) stay separate; this port bundles them and supplies the
/// routing flow as a default method. The default adapter is
/// [`crate::adapters::kernel::DefaultMdUriRouterKernel`].
#[async_trait(?Send)]
pub trait UriRouterKernel: KernelBackend {
    /// The downstream dispatch port (the server-side kernel manager by default).
    fn router(&self) -> &Arc<dyn KernelRouter>;

    /// The pattern → kernel registry (shared `Arc` — override-able wholesale
    /// or entry by entry through the port object).
    fn registry(&self) -> &Arc<dyn UriKernelRegistry>;

    /// This proxy instance's id (stamped into the proxy chain).
    fn instance_id(&self) -> &str;

    /// The markdown parser used to read and stamp the cell.
    fn parser(&self) -> &dyn MarkdownParser;

    /// Hook called with the forwarded message (stamped code) and the stamped
    /// code string, just before routing. Default: no-op — the default adapter
    /// overrides it to write the `dynrt.directives` envelope cache.
    fn on_forwarded(
        &mut self,
        _forwarded: &mut Message,
        _stamped_code: &str,
    ) -> Result<(), ServerError> {
        Ok(())
    }

    /// The routing flow (default method): parse the cell, take the first
    /// UN-stamped directive (the routing target), resolve it via the registry
    /// (self-route refused), stamp it in-band, re-render the cell, run the
    /// `on_forwarded` hook, and forward the original message through the
    /// router. When the cell comes back (multi-hop), the next un-stamped
    /// directive is routed; only when ALL directives are stamped is there
    /// nothing left to route — which is also the loop guard.
    async fn route_cell(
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

        let instance_id = self.instance_id().to_string();
        let registry = self.registry().clone();

        // parse the cell once; the arena stays alive for the stamp insertion
        let arena = dyn_rt_comrak_markdown::domain::Arena::new();
        let mut collector = DirectiveCollector::default();
        let root = dyn_rt_comrak_markdown::application::parse_with(
            self.parser(),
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
        chain.push(instance_id);
        let stamp = stamp_directive(&chain, &first.uri);
        insert_stamp(&arena, root, &first, &stamp).map_err(|err| ServerError::Kernel {
            message: err.to_string(),
        })?;
        let new_code =
            render_cell(self.parser(), &arena, root).map_err(|err| ServerError::Kernel {
                message: err.to_string(),
            })?;

        // forward the ORIGINAL message with the stamped code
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
        self.on_forwarded(&mut forwarded, &new_code)?;

        let mut reply = self.router().route(&target, forwarded, ctx).await?;
        if exec.silent {
            reply.broadcasts.clear();
        }
        Ok(reply)
    }
}
