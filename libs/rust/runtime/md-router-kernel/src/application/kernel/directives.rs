//! Directive extraction (ADR 0018): the comrak-markdown `PostProcessor` that
//! walks a parsed code-cell tree and collects dyn-rt directives. Fenced blocks
//! tagged in their info string (```` ```toml dynrt.<key> ```` or url-like
//! ```` ```toml?dynrt=<key> ````) carry directive payloads — the tag is the true
//! determiner; the `<!--dynrt-directive-->` / `<!--dynrt-kernel-request-->`
//! HTML comments are optional annotations. The md router kernel processes ONLY the
//! first kernel-configuration snippet (`dynrt.md-router-kernel.config`,
//! first-come-first-serve); instruction directives are forwarded raw (the
//! backend handler reads them from the AST).

use dyn_rt_comrak_markdown::domain::{Arena, AstNode, MarkdownParser, NodeValue, PostProcessor};
use dyn_rt_jupyter_server::domain::server::KernelSpec;
use dyn_rt_reflect::{EntityMap, Reflect, as_map, as_sequence, box_reflect};

use crate::domain::kernel::{
    CellDirectives, DIRECTIVE_ENVELOPE_MARKER, DIRECTIVE_INFO_PREFIX, DIRECTIVE_INFO_QUERY,
    Directive, DirectiveKernelRequest, KERNEL_CONFIG_KEY, KERNEL_REQUEST_MARKER,
};
use crate::error::MdRouterKernelError;

/// The `PostProcessor` collecting a cell's [`CellDirectives`]. The info-string
/// tag on a fenced block is the true determiner: any `dynrt.`-tagged fence
/// counts wherever it appears — the `<!--dynrt-directive-->` /
/// `<!--dynrt-kernel-request-->` HTML comments are optional annotations only
/// (see [`parse_comment_marker`]). The FIRST `dynrt.md-router-kernel.config` fence is
/// the kernel request (first-come-first-serve, one per cell); later ones
/// demote to instruction directives.
#[derive(Debug, Default)]
pub struct DirectiveCollector {
    /// The collected cell directives.
    pub cell: CellDirectives,
}

impl PostProcessor for DirectiveCollector {
    fn process_node<'a>(&mut self, _arena: &'a Arena<AstNode<'a>>, node: &'a AstNode<'a>) {
        let data = node.data.borrow();
        if let NodeValue::CodeBlock(block) = &data.value {
            self.visit_code_block(&block.info, &block.literal);
        }
    }
}

impl DirectiveCollector {
    /// Handles a fenced code block: if its info string tags a dyn-rt
    /// directive, record it — the first kernel-config block becomes the
    /// kernel request, everything else is an instruction directive.
    fn visit_code_block(&mut self, info: &str, literal: &str) {
        let Some((format, key)) = parse_code_info(info) else {
            return;
        };
        if key == KERNEL_CONFIG_KEY {
            // first-come-first-serve: only the FIRST kernel-config snippet is
            // processed; later ones with the same tag are ignored
            if self.cell.kernel_request.is_none() {
                self.cell.kernel_request = Some(DirectiveKernelRequest {
                    name: None,
                    tags: Vec::new(),
                    capabilities: Vec::new(),
                    format,
                    raw: literal.trim_end().to_string(),
                });
            }
            return;
        }
        self.cell.instructions.push(Directive {
            key,
            format,
            value: literal.trim_end().to_string(),
        });
    }
}

/// Reads an HTML comment literal as a section marker: the inner text (between
/// `<!--` and `-->`) must be exactly a marker (`dynrt-directive` /
/// `dynrt-kernel-request`); anything else is not a marker.
pub fn parse_comment_marker(literal: &str) -> Option<&'static str> {
    let trimmed = literal.trim();
    let inner = trimmed.strip_prefix("<!--")?.strip_suffix("-->")?;
    match inner.trim() {
        DIRECTIVE_ENVELOPE_MARKER => Some(DIRECTIVE_ENVELOPE_MARKER),
        KERNEL_REQUEST_MARKER => Some(KERNEL_REQUEST_MARKER),
        _ => None,
    }
}

/// Parses a fenced block's info string into `(format, directive key)`. The
/// first whitespace-separated token is the format (`toml` / `json` / …);
/// the rest must tag the block as dyn-rt, either as a `dynrt.<key>` token
/// (```` ```toml dynrt.rust-fn-kernel.invoke ````) or url-like
/// (```` ```toml?dynrt=rust-fn-kernel.invoke ````). Plain info strings are not
/// directives.
pub fn parse_code_info(info: &str) -> Option<(String, String)> {
    let trimmed = info.trim();
    let first = trimmed.split_whitespace().next().unwrap_or("");
    // the format token ends at whitespace or at a url-like `?` query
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
        let key: String = after
            .chars()
            .take_while(|c| !c.is_whitespace() && *c != '&')
            .collect();
        if !key.is_empty() {
            return Some((format.to_string(), key));
        }
    }
    // space-separated `dynrt.<key>` token
    for token in rest.split_whitespace() {
        if let Some(key) = token.strip_prefix(DIRECTIVE_INFO_PREFIX) {
            if !key.is_empty() {
                return Some((format.to_string(), key.to_string()));
            }
        }
    }
    None
}

/// Parses `code` (a code cell's markdown) and runs `f` with the AST root and
/// the extracted [`CellDirectives`]. The arena stays alive for the whole
/// call, so `f` may walk the AST (that is how handlers receive it).
pub fn with_parsed_cell<R>(
    parser: &dyn MarkdownParser,
    code: &str,
    f: impl for<'a> FnOnce(&'a AstNode<'a>, &CellDirectives) -> R,
) -> Result<R, MdRouterKernelError> {
    let arena: Arena<AstNode> = Arena::new();
    let mut collector = DirectiveCollector::default();
    let root = dyn_rt_comrak_markdown::application::parse_with(
        parser,
        &arena,
        code,
        &mut [&mut collector],
    )
    .map_err(|err| MdRouterKernelError::Markdown {
        message: err.to_string(),
    })?;
    Ok(f(root, &collector.cell))
}

/// Parses `code` and extracts its [`CellDirectives`] (AST dropped; use
/// [`with_parsed_cell`] when the AST itself is needed).
pub fn extract_cell(
    parser: &dyn MarkdownParser,
    code: &str,
) -> Result<CellDirectives, MdRouterKernelError> {
    with_parsed_cell(parser, code, |_root, cell| cell.clone())
}

/// Parses a kernel-config snippet as its declared format into a reflect-able
/// tree (normalized cross-format tree, `native=false`). Uses the reflect
/// module's deser helpers (features `toml` / `yaml` / `json` of this crate
/// map to reflect's `serde-toml` / `serde-yaml` / `serde-json`).
pub fn parse_kernel_config(
    format: &str,
    raw: &str,
) -> Result<Box<dyn Reflect>, MdRouterKernelError> {
    #[cfg(any(feature = "toml", feature = "yaml", feature = "json"))]
    {
        dyn_rt_reflect::adapters::extensions::deser::from_str_by_format(format, raw, false).map_err(
            |err| MdRouterKernelError::ConfigParse {
                format: format.to_string(),
                message: err.to_string(),
            },
        )
    }
    #[cfg(not(any(feature = "toml", feature = "yaml", feature = "json")))]
    {
        Err(MdRouterKernelError::ConfigParse {
            format: format.to_string(),
            message: "no config format feature enabled (toml/yaml/json)".to_string(),
        })
    }
}

/// Reads a parsed kernel-config tree into a [`DirectiveKernelRequest`]: `name` (string),
/// `tags` and `capabilities` (string arrays), plus the format/raw provenance.
pub fn kernel_request_of(
    config: &dyn Reflect,
    format: &str,
    raw: &str,
) -> Result<DirectiveKernelRequest, MdRouterKernelError> {
    let mut request = DirectiveKernelRequest {
        name: None,
        tags: Vec::new(),
        capabilities: Vec::new(),
        format: format.to_string(),
        raw: raw.to_string(),
    };
    let map = as_map(config).ok_or_else(|| MdRouterKernelError::ConfigParse {
        format: format.to_string(),
        message: "kernel config is not a map/table".to_string(),
    })?;
    if let Some(name) = map.reflect_get(&box_reflect("name".to_string())) {
        request.name = name.reflect_scalar_string();
    }
    for key in ["tags", "capabilities"] {
        if let Some(value) = map.reflect_get(&box_reflect(key.to_string())) {
            let seq = as_sequence(value).ok_or_else(|| MdRouterKernelError::ConfigParse {
                format: format.to_string(),
                message: format!("kernel config '{key}' is not an array"),
            })?;
            let entries: Vec<String> = seq
                .reflect_iter()
                .filter_map(|item| item.reflect_scalar_string())
                .collect();
            if key == "tags" {
                request.tags = entries;
            } else {
                request.capabilities = entries;
            }
        }
    }
    Ok(request)
}

/// Folds a cell's directives into the `EntityMap` handlers receive: the parsed
/// kernel config tree under `kernel` (when the cell declares a kernel
/// request), plus each instruction directive's raw payload under its full key
/// (last occurrence wins).
pub fn directives_map(cell: &CellDirectives, kernel_config: Option<Box<dyn Reflect>>) -> EntityMap {
    let mut map = EntityMap::new();
    if let Some(config) = kernel_config {
        map.insert("kernel", config);
    }
    for directive in &cell.instructions {
        map.insert(&directive.key, box_reflect(directive.value.clone()));
    }
    map
}

/// Reads a string array from a kernelspec metadata map (`tags` /
/// `capabilities`), empty when absent or not an array.
fn spec_meta_strings(metadata: &EntityMap, key: &str) -> Vec<String> {
    metadata
        .get(key)
        .and_then(as_sequence)
        .map(|seq| {
            seq.reflect_iter()
                .filter_map(|item| item.reflect_scalar_string())
                .collect()
        })
        .unwrap_or_default()
}

/// Resolves a kernel request against the server's kernelspecs: exact `name`
/// match first, then the request's tags in declared order matched against each
/// spec's `metadata.tags`, then likewise for capabilities against
/// `metadata.capabilities`. Returns the selected spec's name.
pub fn select_spec(specs: &[KernelSpec], request: &DirectiveKernelRequest) -> Option<String> {
    if let Some(name) = &request.name {
        if let Some(spec) = specs.iter().find(|s| s.name == *name) {
            return Some(spec.name.clone());
        }
    }
    for tag in &request.tags {
        if let Some(spec) = specs.iter().find(|s| {
            spec_meta_strings(&s.metadata, "tags")
                .iter()
                .any(|t| t == tag)
        }) {
            return Some(spec.name.clone());
        }
    }
    for capability in &request.capabilities {
        if let Some(spec) = specs.iter().find(|s| {
            spec_meta_strings(&s.metadata, "capabilities")
                .iter()
                .any(|c| c == capability)
        }) {
            return Some(spec.name.clone());
        }
    }
    None
}
