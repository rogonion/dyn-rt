//! jsonpath-router-kernel domain, kernel subdomain (ADR 0018/0019): the op
//! URIs the middleware answers to and the resolved-directive model. A routed
//! code cell carries a lookup directive:
//!
//! ```toml
//! # fenced as: ```toml dynrt://jsonpath-router-kernel/lookup
//! key = "$.refs.add"
//! ```
//!
//! The `key` is a JSONPath matched against the shared
//! `JsonPathRegistry<ResolvedDirective>` (lineage/score matching from
//! `dyn-rt-jsonpath`); the matched entry's [`ResolvedDirective`] is injected
//! into the cell as a new un-stamped fence, and the cell goes back to the
//! `dynrt` router.

/// The authority all of this kernel's op URIs live under.
pub const KERNEL_AUTHORITY: &str = "jsonpath-router-kernel";

/// The lookup op: `dynrt://jsonpath-router-kernel/lookup`.
pub const LOOKUP_URI: &str = "dynrt://jsonpath-router-kernel/lookup";

/// The directive a registered JSONPath pattern points at: injected into the
/// cell (as a new un-stamped fence) when its pattern matches a lookup `key`.
/// Stored as parts (not a fence string) so injection builds a clean AST node.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedDirective {
    /// The code-block format token (body content type), e.g. `toml`.
    pub format: String,
    /// The absolute-URI tag of the resolved directive, e.g.
    /// `dynrt://rust-fn-kernel/invoke`.
    pub uri: String,
    /// The fenced body (may be empty for a pure-URI directive).
    pub body: String,
}

impl ResolvedDirective {
    pub fn new(format: &str, uri: &str, body: &str) -> Self {
        ResolvedDirective {
            format: format.to_string(),
            uri: uri.to_string(),
            body: body.to_string(),
        }
    }

    /// The fence info string: `<format> <uri>`.
    pub fn info(&self) -> String {
        format!("{} {}", self.format, self.uri)
    }
}
