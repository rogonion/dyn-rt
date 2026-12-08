//! The pattern engine use cases: `parse_pattern` turns a pattern string into
//! the [`UriPattern`] tree (validating literal runs against the RFC 3986
//! component validators from `dyn-rt-uri`), and `matches` checks a parsed
//! [`Uri`] against it structurally.

use dyn_rt_uri::domain::{
    Authority, Path, Uri, is_valid_query_or_fragment, is_valid_reg_name, is_valid_scheme,
    is_valid_segment,
};

use crate::domain::{
    ChunkPattern, SchemePattern, SegmentPattern, UriPattern, chunk_regex, parse_chunk,
    pattern_scheme_prefix, pattern_starts_with_authority, split_pattern_authority,
    split_pattern_fragment, split_pattern_path, split_pattern_query,
};
use crate::error::UriPatternError;

/// Parses a URI pattern string (zenoh-style + `{a,b}` XOR):
/// `dynrt://md-router-kernel/config`, `mailto:*@gmail.com`, `dynrt://**`, …
pub fn parse_pattern(input: &str) -> Result<UriPattern, UriPatternError> {
    let input = input.trim();
    let Some(prefix_len) = pattern_scheme_prefix(input) else {
        return Err(UriPatternError::InvalidScheme {
            value: input.to_string(),
        });
    };
    let scheme_raw = &input[..prefix_len - 1]; // strip the ':'
    let scheme = if scheme_raw == "*" {
        SchemePattern::Any
    } else if is_valid_scheme(scheme_raw) {
        SchemePattern::Lit(scheme_raw.to_string())
    } else {
        return Err(UriPatternError::InvalidScheme {
            value: scheme_raw.to_string(),
        });
    };
    let rest = &input[prefix_len..];
    // fragment, then query (same order as URI parsing)
    let (rest, fragment) = split_pattern_fragment(rest);
    if let Some(fragment) = fragment {
        if !is_valid_query_or_fragment(fragment) {
            return Err(UriPatternError::InvalidQueryOrFragment {
                value: fragment.to_string(),
            });
        }
    }
    let (rest, query) = split_pattern_query(rest);
    if let Some(query) = query {
        if !is_valid_query_or_fragment(query) {
            return Err(UriPatternError::InvalidQueryOrFragment {
                value: query.to_string(),
            });
        }
    }

    if pattern_starts_with_authority(rest) {
        // hierarchical: //authority-chunk/path-segments
        let after_slashes = &rest[2..];
        let (authority_raw, path_raw) = split_pattern_authority(after_slashes);
        let authority = parse_chunk("authority", authority_raw, authority_chunk_valid)?;
        let mut path = Vec::new();
        // an exact `**` authority chunk swallows authority AND path (zenoh
        // semantics: `**` matches any remaining chunks, so `dynrt://**` is
        // "any hierarchical dynrt URI" and `dynrt://**/config` ends in /config)
        if authority_raw == "**" {
            path.push(SegmentPattern::AnyRest);
        }
        if !path_raw.is_empty() {
            for segment_raw in split_pattern_path(&path_raw[1..]) {
                path.push(parse_segment(segment_raw)?);
            }
        }
        Ok(UriPattern {
            scheme,
            authority: Some(authority),
            path,
            opaque: None,
            query: query.map(str::to_string),
            fragment: fragment.map(str::to_string),
        })
    } else {
        // opaque (or empty rest): one chunk, matched against the rootless path
        let opaque = if rest.is_empty() {
            None
        } else {
            Some(parse_chunk("opaque", rest, is_valid_segment)?)
        };
        Ok(UriPattern {
            scheme,
            authority: None,
            path: Vec::new(),
            opaque,
            query: query.map(str::to_string),
            fragment: fragment.map(str::to_string),
        })
    }
}

/// One path segment pattern: `**` → AnyRest, `*` → AnyOne, else a chunk.
fn parse_segment(raw: &str) -> Result<SegmentPattern, UriPatternError> {
    if raw == "**" {
        return Ok(SegmentPattern::AnyRest);
    }
    if raw == "*" {
        return Ok(SegmentPattern::AnyOne);
    }
    if raw.contains("**") {
        return Err(UriPatternError::InvalidSegment {
            value: raw.to_string(),
        });
    }
    Ok(SegmentPattern::Chunk(parse_chunk(
        "segment",
        raw,
        is_valid_segment,
    )?))
}

/// Authority chunk literals validate against the reg-name charset plus the
/// userinfo/port/IP-literal separator chars (`@ : [ ] %`).
fn authority_chunk_valid(lit: &str) -> bool {
    is_valid_reg_name(lit)
        || lit
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "-._~!$&'()*+,;=@[]:%".contains(c))
}

/// Whether `pattern` matches the parsed absolute `uri` (structurally).
pub fn matches(pattern: &UriPattern, uri: &Uri) -> bool {
    // scheme
    match &pattern.scheme {
        SchemePattern::Lit(s) => {
            if &uri.scheme != s {
                return false;
            }
        }
        SchemePattern::Any => {}
    }
    // authority vs opaque form must line up
    match (&pattern.authority, &pattern.opaque) {
        (Some(authority_chunk), None) => {
            let Some(authority) = &uri.authority else {
                return false;
            };
            if !chunk_matches(authority_chunk, &authority.to_uri_string()) {
                return false;
            }
            let segments: &[String] = match &uri.path {
                Path::Abempty(segs)
                | Path::Absolute(segs)
                | Path::Rootless(segs)
                | Path::Noscheme(segs) => segs,
                Path::Empty => &[],
            };
            if !match_segments(&pattern.path, segments) {
                return false;
            }
        }
        (None, Some(opaque_chunk)) => {
            if uri.authority.is_some() {
                return false;
            }
            // the opaque part is the rootless path's rendered text
            if !chunk_matches(opaque_chunk, &uri.path.to_uri_string()) {
                return false;
            }
        }
        (None, None) => {
            // empty rest: only the empty path, no authority
            if uri.authority.is_some() || !matches!(uri.path, Path::Empty) {
                return false;
            }
        }
        (Some(_), Some(_)) => return false, // unreachable by construction
    }
    // query / fragment: exact when present, wildcard when absent
    if let Some(query) = &pattern.query {
        if uri.query.as_deref() != Some(query.as_str()) {
            return false;
        }
    }
    if let Some(fragment) = &pattern.fragment {
        if uri.fragment.as_deref() != Some(fragment.as_str()) {
            return false;
        }
    }
    true
}

/// Chunk match: compile the chunk to an anchored regex and full-match.
fn chunk_matches(chunk: &ChunkPattern, value: &str) -> bool {
    chunk_regex(chunk).is_match(value)
}

/// Recursive segment matcher (`*` = one segment, `**` = zero or more).
fn match_segments(pattern: &[SegmentPattern], segments: &[String]) -> bool {
    match pattern.split_first() {
        None => segments.is_empty(),
        Some((SegmentPattern::AnyRest, rest)) => {
            // "**" matches zero or more segments: try every split point
            (0..=segments.len()).any(|skip| match_segments(rest, &segments[skip..]))
        }
        Some((SegmentPattern::AnyOne, rest)) => {
            !segments.is_empty() && match_segments(rest, &segments[1..])
        }
        Some((SegmentPattern::Chunk(chunk), rest)) => {
            !segments.is_empty()
                && chunk_matches(chunk, &segments[0])
                && match_segments(rest, &segments[1..])
        }
    }
}

/// Convenience: parse `pattern` and match it against `uri` in one call.
pub fn matches_str(pattern: &str, uri: &Uri) -> Result<bool, UriPatternError> {
    Ok(matches(&parse_pattern(pattern)?, uri))
}

/// Renders an authority for chunk matching (userinfo@host:port).
pub fn authority_string(authority: &Authority) -> String {
    authority.to_uri_string()
}
