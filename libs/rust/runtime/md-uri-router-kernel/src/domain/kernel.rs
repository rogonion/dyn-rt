//! md-uri-router-kernel domain, kernel subdomain (ADR 0018): the in-band stamp
//! address/boundaries, the envelope cache key, and the two ports —
//! [`UriKernelRegistry`] (pattern → kernel) and [`KernelRouter`] (kernel name →
//! downstream dispatch).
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

use std::sync::LazyLock;

use dyn_rt_jupyter_protocol::domain::Message;
use dyn_rt_jupyter_server::domain::server::{ExecutionContext, KernelReply};
use dyn_rt_jupyter_server::error::ServerError;
use dyn_rt_uri::domain::{Uri, UriReference};

use crate::error::MdUriRouterKernelError;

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
/// [`crate::application::kernel::PatternUriKernelRegistry`].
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
pub trait KernelRouter {
    /// Forwards one original client `message` to the running kernel of spec
    /// `kernel_name` (starting it if needed) and returns its reply. This is
    /// exactly the server's normal dispatch path — the downstream kernel
    /// cannot tell it was proxied.
    fn route(
        &self,
        kernel_name: &str,
        message: Message,
        ctx: &ExecutionContext,
    ) -> Result<KernelReply, ServerError>;
}
