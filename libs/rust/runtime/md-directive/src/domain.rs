//! The directive model (ADR 0018/0019, rewritten): a **directive** is a fenced
//! code block in a code cell's markdown whose info string is
//!
//! ```text
//! ```<format> <absolute-URI>        (spaced form)
//! ```<format>?<absolute-URI>        (url-like form)
//! ```
//!
//! - `<absolute-URI>` is the directive's REQUEST LINE, parsed by `dyn-rt-uri`
//!   (RFC 3986): scheme + authority + path address the target, `?query` carries
//!   params. Any scheme works (`dynrt://…`, `https://…`, `mailto:…`) — this
//!   crate declares no scheme of its own. Only ABSOLUTE URIs tag a fence;
//!   relative refs and scheme-less tokens are not tags.
//! - `<format>` is the code-block type token — the body's content type — and is
//!   REQUIRED: a fence without it is plain code, not a directive. It doubles as
//!   a query dimension (`DirectiveQuery::format`).
//! - The fenced literal is the optional BODY: present → payload directive,
//!   empty → pure-URI directive (`body: None`).
//!
//! REST analogy: request line `METHOD /resource?query` ↔ the absolute URI (the
//! operation lives in path/query, e.g. `…/invoke`, `?op=run`); `Content-Type`
//! header ↔ the format token; request body ↔ the fenced literal.

use dyn_rt_uri::application::parse as parse_uri;
use dyn_rt_uri::domain::{Authority, Path, Uri, UriReference};

/// One directive: an absolute-URI tag plus a format and an optional body.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Directive {
    /// The request line (always an absolute URI).
    pub uri: Uri,
    /// The code-block type token (the body's content type) — required.
    pub format: String,
    /// The fenced literal (the body), trimmed; `None` = pure-URI directive.
    pub body: Option<String>,
}

impl Directive {
    /// Whether this directive carries a body (vs a pure-URI directive).
    pub fn has_body(&self) -> bool {
        self.body.is_some()
    }

    /// Whether this directive addresses the same target as the absolute `uri`
    /// string: scheme + authority + path equal (query and body are data, not
    /// identity). `false` for invalid or relative `uri`.
    pub fn is(&self, uri: &str) -> bool {
        match parse_uri(uri) {
            Ok(UriReference::Absolute(other)) => same_target(&self.uri, &other),
            _ => false,
        }
    }

    /// Renders the directive as a fenced block, spaced form:
    /// ```` ```toml dynrt://a/b?x=1\n<body>\n``` ````; a pure-URI directive
    /// renders with no body line: ```` ```text mailto:a@b\n``` ````.
    pub fn to_fence(&self) -> String {
        match &self.body {
            Some(body) => format!(
                "```{} {}\n{}\n```\n",
                self.format,
                self.uri.to_uri_string(),
                body.trim_end()
            ),
            None => format!("```{} {}\n```\n", self.format, self.uri.to_uri_string()),
        }
    }

    /// Url-like form: ```` ```toml?dynrt://a/b\n<body>\n``` ````.
    pub fn to_fence_url(&self) -> String {
        match &self.body {
            Some(body) => format!(
                "```{}?{}\n{}\n```\n",
                self.format,
                self.uri.to_uri_string(),
                body.trim_end()
            ),
            None => format!("```{}?{}\n```\n", self.format, self.uri.to_uri_string()),
        }
    }
}

/// scheme + authority + path equality (query/fragment/body are data).
pub fn same_target(a: &Uri, b: &Uri) -> bool {
    a.scheme == b.scheme && a.authority == b.authority && a.path == b.path
}

/// Parses a fenced block's info string into `(format, absolute URI)`. The format
/// token is REQUIRED. The URI is the first token — in the first token's
/// `?`-query (url-like form) or a later whitespace-separated token (spaced
/// form) — that parses as an ABSOLUTE URI via `dyn-rt-uri`.
pub fn parse_code_info(info: &str) -> Option<(String, Uri)> {
    let trimmed = info.trim();
    let first = trimmed.split_whitespace().next().unwrap_or("");
    let (format, inline) = match first.split_once('?') {
        Some((format, inline)) => (format, inline),
        None => (first, ""),
    };
    if format.is_empty() {
        return None;
    }
    if let Some(uri) = parse_absolute(inline) {
        return Some((format.to_string(), uri));
    }
    for token in trimmed[first.len()..].split_whitespace() {
        if let Some(uri) = parse_absolute(token) {
            return Some((format.to_string(), uri));
        }
    }
    None
}

/// Parses `token` as an absolute URI (a relative reference is not a tag).
fn parse_absolute(token: &str) -> Option<Uri> {
    match parse_uri(token) {
        Ok(UriReference::Absolute(uri)) => Some(uri),
        _ => None,
    }
}

/// A composable query over a cell's directives. Two kinds of dimensions:
/// URI dimensions (`scheme`/`authority`/`authority_prefix`/`path`/`param`)
/// mapped onto the URI tree, and fence-level dimensions (`format` = code-block
/// type, `has_body`). Every set condition is ANDed in `matches`.
#[derive(Debug, Clone, Default)]
pub struct DirectiveQuery {
    scheme: Option<String>,
    authority: Option<String>,
    authority_prefix: Option<String>,
    path: Option<String>,
    format: Option<String>,
    has_body: Option<bool>,
    params: Vec<(String, Option<String>)>,
}

impl DirectiveQuery {
    pub fn new() -> Self {
        DirectiveQuery::default()
    }

    /// Exact scheme match (`dynrt`).
    pub fn scheme(mut self, scheme: &str) -> Self {
        self.scheme = Some(scheme.to_string());
        self
    }

    /// Exact authority match (`user@host:8080` — the full rendered authority).
    pub fn authority(mut self, authority: &str) -> Self {
        self.authority = Some(authority.to_string());
        self
    }

    /// Dot-label prefix on the authority's host (`md-router-kernel` matches
    /// `md-router-kernel.config`).
    pub fn authority_prefix(mut self, prefix: &str) -> Self {
        self.authority_prefix = Some(prefix.to_string());
        self
    }

    /// Exact single-segment path match (`config` for path ["config"]).
    pub fn path(mut self, path: &str) -> Self {
        self.path = Some(path.to_string());
        self
    }

    /// Code-block type / content-type filter (`format("toml")`).
    pub fn format(mut self, format: &str) -> Self {
        self.format = Some(format.to_string());
        self
    }

    /// Body presence: `has_body(true)` = payload directives only,
    /// `has_body(false)` = pure-URI directives only.
    pub fn has_body(mut self, has_body: bool) -> Self {
        self.has_body = Some(has_body);
        self
    }

    /// URI query param: `param("op", Some("run"))` matches `?op=run`
    /// (percent-decoded); `param("op", None)` matches param presence.
    pub fn param(mut self, key: &str, value: Option<&str>) -> Self {
        self.params
            .push((key.to_string(), value.map(|v| v.to_string())));
        self
    }

    /// Whether `directive` satisfies every condition set on this query.
    pub fn matches(&self, directive: &Directive) -> bool {
        let uri = &directive.uri;
        if let Some(scheme) = &self.scheme {
            if &uri.scheme != scheme {
                return false;
            }
        }
        if let Some(authority) = &self.authority {
            let rendered = uri
                .authority
                .as_ref()
                .map(Authority::to_uri_string)
                .unwrap_or_default();
            if rendered != *authority {
                return false;
            }
        }
        if let Some(prefix) = &self.authority_prefix {
            let host = uri
                .authority
                .as_ref()
                .map(|a| a.host.to_uri_string())
                .unwrap_or_default();
            let matches = host == *prefix
                || host
                    .strip_prefix(prefix.as_str())
                    .is_some_and(|rest| rest.starts_with('.'));
            if !matches {
                return false;
            }
        }
        if let Some(path) = &self.path {
            let single = match &uri.path {
                Path::Abempty(segs)
                | Path::Absolute(segs)
                | Path::Rootless(segs)
                | Path::Noscheme(segs) => segs.len() == 1 && segs[0] == *path,
                Path::Empty => false,
            };
            if !single {
                return false;
            }
        }
        if let Some(format) = &self.format {
            if &directive.format != format {
                return false;
            }
        }
        if let Some(has_body) = self.has_body {
            if directive.has_body() != has_body {
                return false;
            }
        }
        if !self.params.is_empty() {
            let pairs = dyn_rt_uri::application::query_pairs(uri)
                .ok()
                .flatten()
                .unwrap_or_default();
            for (k, v) in &self.params {
                let found = pairs
                    .iter()
                    .find(|(pk, _)| pk == k)
                    .map(|(_, pv)| pv.as_str());
                match v {
                    Some(expected) => {
                        if found != Some(expected.as_str()) {
                            return false;
                        }
                    }
                    None => {
                        if found.is_none() {
                            return false;
                        }
                    }
                }
            }
        }
        true
    }
}
