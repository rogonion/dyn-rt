//! The generic dyn-rt markdown-directive model (ADR 0018): fenced code blocks
//! whose info string carries a URI-like tag. Grammar:
//!
//! ```text
//! ```<type> dynrt.<domain>[/path...][?query]     (spaced form)
//! ```<type>?dynrt=<domain>[/path][?query]        (url-like form)
//! ```
//!
//! - `<type>` is the code-block type / payload format (toml, json, yaml, … —
//!   free-form, not locked to a list) and is REQUIRED: a fence without a type
//!   token is not a directive. It doubles as a search dimension —
//!   `DirectiveQuery::format("toml")` / `manager.by_format("toml")` select only
//!   directives of that type.
//! - dots belong to the DOMAIN (host labels, URI-canonical), slashes introduce
//!   the PATH, `?` starts the QUERY (search params `k=v&k2=v2`).
//!
//! Examples: `dynrt.md-router-kernel.config?op=run` (domain
//! `md-router-kernel.config`, query `op=run`), `dynrt.rust-fn-kernel.invoke/run`
//! (domain `rust-fn-kernel.invoke`, path `run`).

/// The `dynrt.` marker in a fenced block's info string (spaced form).
pub const DIRECTIVE_INFO_PREFIX: &str = "dynrt.";

/// The url-like in-line marker variant (`?dynrt=<key>`).
pub const DIRECTIVE_INFO_QUERY: &str = "dynrt=";

/// The optional HTML comment annotation marking the directive envelope:
/// `<!--dynrt-directive-->`. Purely cosmetic — the info-string tags are the true
/// determiners.
pub const DIRECTIVE_ENVELOPE_MARKER: &str = "dynrt-directive";

/// A parsed directive key: URI-like, after the `dynrt.` / `dynrt=` marker.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct DirectiveKey {
    /// Dot-separated domain labels, e.g. `md-router-kernel.config`.
    pub domain: String,
    /// Slash-separated path segments, e.g. `["run"]` for `dynrt.a.b/run`.
    pub path: Vec<String>,
    /// Search params in order, e.g. `[("op", "run")]` for `?op=run`.
    pub query: Vec<(String, String)>,
}

impl DirectiveKey {
    /// Builds a key from parts.
    pub fn from_parts(domain: &str, path: &[&str], query: &[(String, String)]) -> Option<Self> {
        let key = Self {
            domain: domain.to_string(),
            path: path.iter().map(|s| s.to_string()).collect(),
            query: query.to_vec(),
        };
        if key.is_valid() { Some(key) } else { None }
    }

    /// Parses a raw tag (after the marker), e.g. `md-router-kernel.config?op=run`
    /// or `rust-fn-kernel.invoke/run`. Returns `None` for invalid keys.
    pub fn parse(raw: &str) -> Option<Self> {
        let (rest, query) = match raw.split_once('?') {
            Some((rest, q)) => (rest, q),
            None => (raw, ""),
        };
        let mut query_pairs = Vec::new();
        for pair in query.split('&').filter(|p| !p.is_empty()) {
            match pair.split_once('=') {
                Some((k, v)) => query_pairs.push((k.to_string(), v.to_string())),
                None => query_pairs.push((pair.to_string(), String::new())),
            }
        }
        let mut segments = rest.split('/');
        let domain = segments.next().unwrap_or("");
        let path: Vec<String> = segments.map(|s| s.to_string()).collect();
        Self::from_parts(
            domain,
            &path.iter().map(|s| s.as_str()).collect::<Vec<_>>(),
            &query_pairs,
        )
    }

    /// Canonical re-render for fences: `domain[/path][?query]` (without marker).
    pub fn to_tag_string(&self) -> String {
        let mut tag = self.domain.clone();
        for segment in &self.path {
            tag.push('/');
            tag.push_str(segment);
        }
        if !self.query.is_empty() {
            tag.push('?');
            let pairs: Vec<String> = self
                .query
                .iter()
                .map(|(k, v)| {
                    if v.is_empty() {
                        k.clone()
                    } else {
                        format!("{k}={v}")
                    }
                })
                .collect();
            tag.push_str(&pairs.join("&"));
        }
        tag
    }

    /// First query param value with `name`, if present.
    pub fn param(&self, name: &str) -> Option<&str> {
        self.query
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.as_str())
    }

    /// Whether this key's domain starts with the dot-label `prefix`
    /// (e.g. prefix `md-router-kernel` matches domain `md-router-kernel.config`).
    pub fn domain_has_prefix(&self, prefix: &str) -> bool {
        self.domain == prefix
            || self
                .domain
                .strip_prefix(prefix)
                .is_some_and(|rest| rest.starts_with('.'))
    }

    fn is_valid(&self) -> bool {
        valid_domain(&self.domain)
            && self
                .path
                .iter()
                .all(|s| !s.is_empty() && s.chars().all(valid_label_char))
    }
}

fn valid_domain(domain: &str) -> bool {
    !domain.is_empty()
        && domain
            .split('.')
            .all(|label| !label.is_empty() && label.chars().all(valid_label_char))
}

fn valid_label_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '-' || c == '_'
}

/// One extracted directive: a tagged fenced block.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Directive {
    /// The parsed URI-like key.
    pub key: DirectiveKey,
    /// The code-block type (info-string first token) — REQUIRED, also the
    /// payload format and a search dimension.
    pub format: String,
    /// The fenced block's literal (the payload).
    pub value: String,
}

impl Directive {
    /// Renders the directive as a fenced markdown block, spaced tag form:
    /// ```` ```toml dynrt.<tag>\n<payload>\n``` ````.
    pub fn to_fence(&self) -> String {
        format!(
            "```{} {DIRECTIVE_INFO_PREFIX}{}\n{}\n```\n",
            self.format,
            self.key.to_tag_string(),
            self.value.trim_end()
        )
    }

    /// Url-like tag form: ```` ```toml?dynrt=<tag>\n<payload>\n``` ````.
    pub fn to_fence_url(&self) -> String {
        format!(
            "```{}?{DIRECTIVE_INFO_QUERY}{}\n{}\n```\n",
            self.format,
            self.key.to_tag_string(),
            self.value.trim_end()
        )
    }
}

/// A composable structured query over a cell's directives.
#[derive(Debug, Clone, Default)]
pub struct DirectiveQuery {
    domain: Option<String>,
    prefix: Option<String>,
    path: Option<String>,
    format: Option<String>,
    params: Vec<(String, Option<String>)>,
}

impl DirectiveQuery {
    pub fn new() -> Self {
        DirectiveQuery::default()
    }

    /// Exact domain match (`md-router-kernel.config`).
    pub fn domain(mut self, domain: &str) -> Self {
        self.domain = Some(domain.to_string());
        self
    }

    /// Dot-label domain prefix (`md-router-kernel` matches `md-router-kernel.*`).
    pub fn domain_prefix(mut self, prefix: &str) -> Self {
        self.prefix = Some(prefix.to_string());
        self
    }

    /// Exact path match (`run` for path ["run"]).
    pub fn path(mut self, path: &str) -> Self {
        self.path = Some(path.to_string());
        self
    }

    /// Code-block type / payload format filter: `format("toml")`.
    pub fn format(mut self, format: &str) -> Self {
        self.format = Some(format.to_string());
        self
    }

    /// Query param: `param("op", Some("run"))` = `?op=run`; `param("op", None)` = param present.
    pub fn param(mut self, key: &str, value: Option<&str>) -> Self {
        self.params
            .push((key.to_string(), value.map(|v| v.to_string())));
        self
    }

    /// Whether `directive` satisfies every condition set on this query.
    pub fn matches(&self, directive: &Directive) -> bool {
        let key = &directive.key;
        if let Some(format) = &self.format {
            if &directive.format != format {
                return false;
            }
        }
        if let Some(domain) = &self.domain {
            if &key.domain != domain {
                return false;
            }
        }
        if let Some(prefix) = &self.prefix {
            if !key.domain_has_prefix(prefix) {
                return false;
            }
        }
        if let Some(path) = &self.path {
            if key.path.len() != 1 || key.path[0] != *path {
                return false;
            }
        }
        for (k, v) in &self.params {
            match v {
                Some(expected) => {
                    if key.param(k) != Some(expected.as_str()) {
                        return false;
                    }
                }
                None => {
                    if !key.query.iter().any(|(qk, _)| qk == k) {
                        return false;
                    }
                }
            }
        }
        true
    }
}

/// Parses a fenced block's info string into `(code-block type, directive key)`.
/// The type token is REQUIRED — the directive's backing language/format — so a
/// bare `dynrt.<key>` fence (no type) is not a directive. The tag is recognized
/// in spaced (`toml dynrt.<key>`) or url-like (`toml?dynrt=<key>`) form; plain
/// info strings are not directives.
pub fn parse_code_info(info: &str) -> Option<(String, DirectiveKey)> {
    let trimmed = info.trim();
    let first = trimmed.split_whitespace().next().unwrap_or("");
    let (format, query) = match first.split_once('?') {
        Some((format, query)) => (format, query),
        None => (first, ""),
    };
    let rest = &trimmed[first.len()..];
    if format.is_empty() {
        return None;
    }
    // url-like `dynrt=<key>` query param (in the first token's query or later)
    let haystack = if query.is_empty() { rest } else { query };
    if let Some(pos) = haystack.find(DIRECTIVE_INFO_QUERY) {
        let after = &haystack[pos + DIRECTIVE_INFO_QUERY.len()..];
        let raw_key: String = after
            .chars()
            .take_while(|c| !c.is_whitespace() && *c != '&')
            .collect();
        if let Some(key) = DirectiveKey::parse(&raw_key) {
            return Some((format.to_string(), key));
        }
    }
    // space-separated `dynrt.<key>` token
    for token in rest.split_whitespace() {
        if let Some(tag) = token.strip_prefix(DIRECTIVE_INFO_PREFIX) {
            if let Some(key) = DirectiveKey::parse(tag) {
                return Some((format.to_string(), key));
            }
        }
    }
    None
}
