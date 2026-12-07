//! md router kernel domain, kernel subdomain (ADR 0018): the dyn-rt directive model
//! and the [`KernelRouter`] port. The md router kernel is a PURE PROXY: a code cell
//! is markdown, and the first fenced block tagged in its info string
//! ```` ```toml dynrt.md-router-kernel.config ```` (or url-like ```` ```toml?dynrt=md-router-kernel.config ````)
//! is the kernel configuration — a SUPERSET of the kernelspec shape (`name`,
//! `display_name`, `language`, plus `tags` / `capabilities` / `metadata`).
//! The md router kernel parses only that snippet, resolves it against the kernelspecs
//! the server offers, and forwards the ORIGINAL request message to that
//! kernel via the [`KernelRouter`]. Everything else in the cell is passed
//! through untouched — the downstream kernel parses the markdown itself.
//! `<!--dynrt-directive-->` / `<!--dynrt-kernel-request-->` HTML comments are
//! optional annotations.

use dyn_rt_jupyter_protocol::domain::Message;
use dyn_rt_jupyter_server::domain::server::{ExecutionContext, KernelReply, KernelSpec};
use dyn_rt_jupyter_server::error::ServerError;

/// The optional HTML comment annotation marking the directive envelope:
/// `<!--dynrt-directive-->`. Purely cosmetic — the info-string tags on fenced
/// blocks are the true determiners.
pub const DIRECTIVE_ENVELOPE_MARKER: &str = "dynrt-directive";

/// The optional HTML comment annotation marking the kernel-request section:
/// `<!--dynrt-kernel-request-->`. Purely cosmetic.
pub const KERNEL_REQUEST_MARKER: &str = "dynrt-kernel-request";

/// The directive key of the kernel-configuration fenced block,
/// e.g. ```` ```toml dynrt.md-router-kernel.config ````. Only the FIRST such snippet
/// in a cell is processed (first-come-first-serve).
pub const KERNEL_CONFIG_KEY: &str = "md-router-kernel.config";

/// The `dynrt.` marker in a fenced block's info string (`toml dynrt.<key>`).
pub const DIRECTIVE_INFO_PREFIX: &str = "dynrt.";

/// The url-like in-line marker variant (`toml?dynrt=<key>`).
pub const DIRECTIVE_INFO_QUERY: &str = "dynrt=";

/// Envelope metadata key the md router kernel stamps onto a forwarded message
/// (`dynrt.proxied_by` = the proxying instance id). Any md-router-kernel instance
/// receiving an already-stamped message refuses to proxy again — the loop
/// guard that also works across distributed/remote md-router-kernel instances.
pub const PROXY_STAMP_KEY: &str = "dynrt.proxied_by";

/// Envelope metadata key holding the chain of proxy instance ids that have
/// already routed the message (`dynrt.proxy_chain`, a string array).
pub const PROXY_CHAIN_KEY: &str = "dynrt.proxy_chain";

/// One extracted instruction directive, in document order (forwarded raw —
/// the md router kernel never interprets these).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Directive {
    /// The full directive key after the `dynrt.` / `dynrt=` marker.
    pub key: String,
    /// The fenced block's format token (`toml` / `json` / `yaml` / …).
    pub format: String,
    /// The fenced block's literal (the payload).
    pub value: String,
}

/// The kernel-request directive's data shape: which server kernelspec should
/// execute the cell. Mirrors the kernelspec shape (superset): `name` matches
/// `KernelSpec::name`; `tags` / `capabilities` match against the spec's
/// `metadata` arrays. Derives serde so the shape serializes to/from toml, json
/// and yaml payloads (the format crates are used only in
/// `adapters::directive_serde`); `format`/`raw` are parse provenance and are
/// skipped by serde.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct DirectiveKernelRequest {
    /// The exact kernelspec name (`name = "rust-fn"` in the config).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// Tags, in declared order (order = importance for matching).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
    /// Capabilities, in declared order (order = importance for matching).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub capabilities: Vec<String>,
    /// The config snippet's format token (parse provenance; not serialized).
    #[serde(skip)]
    pub format: String,
    /// The raw config snippet text (parse provenance; not serialized).
    #[serde(skip)]
    pub raw: String,
}

/// Everything the md router kernel extracts from one code cell: the kernel request
/// (from the first `dynrt.md-router-kernel.config` snippet) plus the instruction
/// directives (passed through, not interpreted).
#[derive(Debug, Default, Clone)]
pub struct CellDirectives {
    /// The kernel request, if the cell declares one.
    pub kernel_request: Option<DirectiveKernelRequest>,
    /// Instruction directives, in document order.
    pub instructions: Vec<Directive>,
}

/// PORT: the server-side kernel registry the md router kernel proxies into.
/// Implementation: [`crate::adapters::kernel::ServerKernelRouter`] over the
/// jupyter-server's `DefaultKernelManager` — so downstream kernels are ordinary
/// server kernels, addressed by kernelspec name and speaking the same
/// `KernelBackend` port as session-bound kernels.
pub trait KernelRouter {
    /// The kernelspecs the server offers (for resolving a kernel request).
    fn list_specs(&self) -> Result<Vec<KernelSpec>, ServerError>;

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
