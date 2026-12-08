//! The URI pattern tree and grammar (zenoh-style key expressions over RFC 3986
//! URIs, plus `{a,b}` XOR alternation):
//!
//! ```text
//! pattern = scheme ":" rest [ "?" query ] [ "#" fragment ]
//! scheme  = literal-scheme / "*"
//! rest    = "//" authority-chunk [ "/" path ]   (hierarchical)
//!         / opaque-chunk                          (no "//", e.g. mailto:*@gmail.com)
//!         / ""                                    (empty rest)
//! chunk   = literal* with "*" (any substring; crosses "/" in opaque chunks)
//!           and "{a,b}" (XOR alternation of literals)
//! path    = segment ( "/" segment )*  — segment = chunk / "*" / "**"
//! "*" as a full path segment matches exactly one segment; "**" matches zero
//! or more segments. An exact "**" as the AUTHORITY chunk additionally
//! swallows the whole path (`dynrt://**` = any hierarchical dynrt URI).
//! ?query / #frag match exactly when present, else wildcard.
//! ```
//!
//! Matching is structural, against the parsed `dyn-rt-uri` tree.

use std::sync::LazyLock;

use regex::Regex;

// --- named pattern-splitting regexes (ADR 0005) --------------------------------

/// The scheme prefix of a pattern, literal or `*`: `^(scheme|\*):`.
static RE_PATTERN_SCHEME: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^([A-Za-z][A-Za-z0-9+.\-]*|\*):").expect("pattern scheme regex"));

/// The "//" introducing a hierarchical pattern's authority.
static RE_PATTERN_AUTHORITY_PREFIX: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^//").expect("pattern authority prefix"));

/// Locates the first "/" separating authority from path.
static RE_PATTERN_AUTHORITY_SPLIT: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"/").expect("pattern authority split"));

/// Splits the path into segment patterns on "/".
static RE_PATTERN_PATH_SPLIT: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"/").expect("pattern path split"));

/// Splits off the pattern's query at the first "?".
static RE_PATTERN_QUERY_SPLIT: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\?").expect("pattern query split"));

/// Splits off the pattern's fragment at the first "#".
static RE_PATTERN_FRAGMENT_SPLIT: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"#").expect("pattern fragment split"));

/// A `{a,b}` alternation inside a chunk.
static RE_CHUNK_ALT: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\{([^{}]*)\}").expect("chunk alt regex"));

/// A `*` wildcard inside a chunk.
static RE_CHUNK_STAR: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\*").expect("chunk star regex"));

// --- the pattern tree -----------------------------------------------------------

/// The scheme part of a pattern.
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum SchemePattern {
    /// An exact scheme (`dynrt`).
    Lit(String),
    /// `*` — any scheme.
    Any,
}

/// One part of a chunk pattern.
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum ChunkPart {
    /// Literal text (validated per component).
    Lit(String),
    /// `*` — any substring within the chunk.
    Star,
    /// `{a,b}` — XOR: one of the literal alternatives.
    Alt(Vec<String>),
}

/// A chunk pattern: authority, opaque part, or a single path segment.
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ChunkPattern {
    pub parts: Vec<ChunkPart>,
}

/// One path segment pattern.
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum SegmentPattern {
    /// A chunk pattern (may embed `*` / `{a,b}`).
    Chunk(ChunkPattern),
    /// `*` as a full segment — exactly one segment.
    AnyOne,
    /// `**` as a full segment — zero or more segments.
    AnyRest,
}

/// A parsed URI pattern.
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct UriPattern {
    pub scheme: SchemePattern,
    /// Hierarchical patterns (`//…`) carry an authority chunk + path segments.
    pub authority: Option<ChunkPattern>,
    pub path: Vec<SegmentPattern>,
    /// Opaque patterns (no `//`) carry one opaque chunk instead.
    pub opaque: Option<ChunkPattern>,
    /// Exact-match query when present; absent = wildcard.
    pub query: Option<String>,
    /// Exact-match fragment when present; absent = wildcard.
    pub fragment: Option<String>,
}

impl UriPattern {
    /// Canonical re-render of the pattern string.
    pub fn to_pattern_string(&self) -> String {
        let mut out = match &self.scheme {
            SchemePattern::Lit(s) => format!("{s}:"),
            SchemePattern::Any => "*:".to_string(),
        };
        if let Some(authority) = &self.authority {
            out.push_str("//");
            out.push_str(&authority.to_chunk_string());
        }
        if let Some(opaque) = &self.opaque {
            out.push_str(&opaque.to_chunk_string());
        }
        // an exact `**` authority carries an implicit any-rest path segment
        // (added by the parser); don't render it as a second `/**`
        let implicit_anyrest = matches!(&self.authority, Some(a) if a.is_star_star())
            && matches!(self.path.first(), Some(SegmentPattern::AnyRest));
        for (index, segment) in self.path.iter().enumerate() {
            if implicit_anyrest && index == 0 {
                continue;
            }
            out.push('/');
            out.push_str(&segment.to_segment_string());
        }
        if let Some(query) = &self.query {
            out.push('?');
            out.push_str(query);
        }
        if let Some(fragment) = &self.fragment {
            out.push('#');
            out.push_str(fragment);
        }
        out
    }
}

impl ChunkPattern {
    /// Whether this chunk is exactly `**` (two stars, no literals/alts).
    pub fn is_star_star(&self) -> bool {
        self.parts.len() == 2 && self.parts.iter().all(|p| matches!(p, ChunkPart::Star))
    }

    fn to_chunk_string(&self) -> String {
        self.parts
            .iter()
            .map(|part| match part {
                ChunkPart::Lit(s) => s.clone(),
                ChunkPart::Star => "*".to_string(),
                ChunkPart::Alt(alts) => format!("{{{}}}", alts.join(",")),
            })
            .collect()
    }
}

impl SegmentPattern {
    fn to_segment_string(&self) -> String {
        match self {
            SegmentPattern::Chunk(chunk) => chunk.to_chunk_string(),
            SegmentPattern::AnyOne => "*".to_string(),
            SegmentPattern::AnyRest => "**".to_string(),
        }
    }
}

// --- chunk parsing (named regexes, explicit ordered steps) -----------------------

/// Parses a chunk (authority / opaque / one segment) into parts: `{a,b}` alts
/// first, then `*` stars, literals in between.
pub(crate) fn parse_chunk(
    component: &'static str,
    raw: &str,
    valid: fn(&str) -> bool,
) -> Result<ChunkPattern, crate::error::UriPatternError> {
    // collect alt and star spans, in order
    let mut spans: Vec<(usize, usize, ChunkPart)> = Vec::new();
    for cap in RE_CHUNK_ALT.captures_iter(raw) {
        let alts: Vec<String> = cap[1]
            .split(',')
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();
        if alts.is_empty() || cap[1].contains('*') {
            return Err(crate::error::UriPatternError::InvalidChunk {
                component,
                value: raw.to_string(),
            });
        }
        for alt in &alts {
            if !valid(alt) {
                return Err(crate::error::UriPatternError::InvalidChunk {
                    component,
                    value: raw.to_string(),
                });
            }
        }
        spans.push((
            cap.get(0).expect("whole match").start(),
            cap.get(0).expect("whole match").end(),
            ChunkPart::Alt(alts),
        ));
    }
    for m in RE_CHUNK_STAR.find_iter(raw) {
        // a '*' inside an alternation was already rejected above; bare stars:
        if !spans
            .iter()
            .any(|(s, e, _)| *s <= m.start() && m.start() < *e)
        {
            spans.push((m.start(), m.end(), ChunkPart::Star));
        }
    }
    spans.sort_by_key(|(s, _, _)| *s);
    // literal runs between spans must be valid for the component
    let mut parts = Vec::new();
    let mut pos = 0;
    for (start, end, part) in spans {
        if start > pos {
            let lit = &raw[pos..start];
            if !valid(lit) {
                return Err(crate::error::UriPatternError::InvalidChunk {
                    component,
                    value: raw.to_string(),
                });
            }
            parts.push(ChunkPart::Lit(lit.to_string()));
        }
        parts.push(part);
        pos = end;
    }
    if pos < raw.len() {
        let lit = &raw[pos..];
        if !valid(lit) {
            return Err(crate::error::UriPatternError::InvalidChunk {
                component,
                value: raw.to_string(),
            });
        }
        parts.push(ChunkPart::Lit(lit.to_string()));
    }
    Ok(ChunkPattern { parts })
}

/// Compiles a chunk pattern to an anchored regex (literals escaped, `*` → `.*`,
/// `{a,b}` → `(?:a|b)`).
pub(crate) fn chunk_regex(chunk: &ChunkPattern) -> Regex {
    let mut body = String::new();
    for part in &chunk.parts {
        match part {
            ChunkPart::Lit(s) => body.push_str(&regex::escape(s)),
            ChunkPart::Star => body.push_str(".*"),
            ChunkPart::Alt(alts) => {
                body.push_str("(?:");
                body.push_str(
                    &alts
                        .iter()
                        .map(|a| regex::escape(a))
                        .collect::<Vec<_>>()
                        .join("|"),
                );
                body.push(')');
            }
        }
    }
    Regex::new(&format!("^{body}$")).expect("chunk regex")
}

pub(crate) fn pattern_scheme_prefix(input: &str) -> Option<usize> {
    RE_PATTERN_SCHEME.captures(input).map(|cap| cap[0].len())
}

pub(crate) fn pattern_starts_with_authority(input: &str) -> bool {
    RE_PATTERN_AUTHORITY_PREFIX.is_match(input)
}

pub(crate) fn split_pattern_authority(input: &str) -> (&str, &str) {
    match RE_PATTERN_AUTHORITY_SPLIT.find(input) {
        Some(m) => (&input[..m.start()], &input[m.start()..]),
        None => (input, ""),
    }
}

pub(crate) fn split_pattern_path(path: &str) -> Vec<&str> {
    RE_PATTERN_PATH_SPLIT.split(path).collect()
}

pub(crate) fn split_pattern_query(input: &str) -> (&str, Option<&str>) {
    match RE_PATTERN_QUERY_SPLIT.splitn(input, 2).collect::<Vec<_>>()[..] {
        [rest, query] => (rest, Some(query)),
        [rest] => (rest, None),
        _ => unreachable!(),
    }
}

pub(crate) fn split_pattern_fragment(input: &str) -> (&str, Option<&str>) {
    match RE_PATTERN_FRAGMENT_SPLIT
        .splitn(input, 2)
        .collect::<Vec<_>>()[..]
    {
        [rest, fragment] => (rest, Some(fragment)),
        [rest] => (rest, None),
        _ => unreachable!(),
    }
}
