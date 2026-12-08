//! The parse / render use cases (RFC 3986): `parse` turns a string into the
//! [`UriReference`] tree with 100% ABNF validation, `render` turns a tree back
//! into its canonical string (section 5.3). The steps below follow the grammar
//! in an explicit ordered sequence (ADR 0005), splitting with the named regexes
//! in `domain`.

use crate::domain::{
    Authority, Host, IpLiteral, Ipv4Address, Ipv6Address, Path, RelativeRef, Uri, UriReference,
    has_only_valid_pct, is_valid_ipv_future, is_valid_ipv4, is_valid_port,
    is_valid_query_or_fragment, is_valid_reg_name, is_valid_scheme, is_valid_segment,
    is_valid_segment_nz_nc, is_valid_userinfo, scheme_prefix_len, split_authority_from_path,
    split_fragment, split_path_segments, split_port, split_query, split_userinfo,
    starts_with_authority,
};
use crate::error::UriError;

/// Parses `input` as a URI reference (absolute URI or relative reference,
/// RFC 3986 section 4.1) into the tree, validating every component.
pub fn parse(input: &str) -> Result<UriReference, UriError> {
    // 1. fragment: split at the first '#', validate pchar / "/" / "?"
    let (rest, fragment) = split_fragment(input);
    if let Some(fragment) = fragment {
        check_pct("fragment", fragment)?;
        if !is_valid_query_or_fragment(fragment) {
            return Err(UriError::InvalidFragment {
                value: fragment.to_string(),
            });
        }
    }
    // 2. query: split at the first '?', validate pchar / "/" / "?"
    let (rest, query) = split_query(rest);
    if let Some(query) = query {
        check_pct("query", query)?;
        if !is_valid_query_or_fragment(query) {
            return Err(UriError::InvalidQuery {
                value: query.to_string(),
            });
        }
    }
    // 3. scheme: `ALPHA *( ... ) ":"` at the start -> absolute URI, else relative-ref
    if let Some(prefix_len) = scheme_prefix_len(rest) {
        let scheme = rest[..prefix_len - 1].to_string();
        if !is_valid_scheme(&scheme) {
            return Err(UriError::InvalidScheme { value: scheme });
        }
        let after_scheme = &rest[prefix_len..];
        let (authority, path) = parse_hier_part(after_scheme)?;
        Ok(UriReference::Absolute(Uri {
            scheme,
            authority,
            path,
            query: query.map(str::to_string),
            fragment: fragment.map(str::to_string),
        }))
    } else {
        let (authority, path) = parse_relative_part(rest)?;
        Ok(UriReference::Relative(RelativeRef {
            authority,
            path,
            query: query.map(str::to_string),
            fragment: fragment.map(str::to_string),
        }))
    }
}

/// Renders a parsed tree back to its canonical string (section 5.3).
pub fn render(reference: &UriReference) -> String {
    reference.to_uri_string()
}

/// hier-part = "//" authority path-abempty / path-absolute / path-rootless / path-empty.
fn parse_hier_part(rest: &str) -> Result<(Option<Authority>, Path), UriError> {
    if starts_with_authority(rest) {
        let after_slashes = &rest[2..];
        let (authority_str, path_str) = split_authority_from_path(after_slashes);
        let authority = parse_authority(authority_str)?;
        let path = parse_path_abempty(path_str)?;
        Ok((Some(authority), path))
    } else {
        let path = parse_path_no_authority(rest)?;
        Ok((None, path))
    }
}

/// relative-part = "//" authority path-abempty / path-absolute / path-noscheme / path-empty.
fn parse_relative_part(rest: &str) -> Result<(Option<Authority>, Path), UriError> {
    if starts_with_authority(rest) {
        let after_slashes = &rest[2..];
        let (authority_str, path_str) = split_authority_from_path(after_slashes);
        let authority = parse_authority(authority_str)?;
        let path = parse_path_abempty(path_str)?;
        Ok((Some(authority), path))
    } else if rest.starts_with('/') {
        let path = parse_path_absolute(rest)?;
        Ok((None, path))
    } else if rest.is_empty() {
        Ok((None, Path::Empty))
    } else {
        // path-noscheme: the first segment must not contain ':'
        let segments = split_path_segments(rest);
        if !segments.is_empty() && !is_valid_segment_nz_nc(segments[0]) {
            return Err(UriError::InvalidPath {
                value: rest.to_string(),
            });
        }
        let path = parse_path_segments("path-noscheme", rest, Path::Noscheme)?;
        Ok((None, path))
    }
}

/// path-abempty after an authority: starts with '/' or is empty; segments are
/// *pchar. An empty path normalizes to `Path::Empty` (renders the same, keeps
/// build/parse trees equal).
fn parse_path_abempty(path_str: &str) -> Result<Path, UriError> {
    if path_str.is_empty() {
        return Ok(Path::Empty);
    }
    // path_str starts with '/': split gives a leading "" which is not a segment
    let raw = split_path_segments(path_str);
    let segments = &raw[1..];
    for segment in segments {
        check_pct("path", segment)?;
        if !is_valid_segment(segment) {
            return Err(UriError::InvalidPath {
                value: path_str.to_string(),
            });
        }
    }
    Ok(Path::Abempty(
        segments.iter().map(|s| s.to_string()).collect(),
    ))
}

/// path-absolute (starts with '/') or path-rootless / path-empty for hier-part.
fn parse_path_no_authority(rest: &str) -> Result<Path, UriError> {
    if rest.is_empty() {
        return Ok(Path::Empty);
    }
    if rest.starts_with('/') {
        return parse_path_absolute(rest);
    }
    parse_path_segments("path-rootless", rest, Path::Rootless)
}

/// path-absolute = "/" [ segment-nz *( "/" segment ) ].
fn parse_path_absolute(path_str: &str) -> Result<Path, UriError> {
    let raw = split_path_segments(path_str);
    let segments = &raw[1..]; // drop the "" before the leading '/'
    for segment in segments {
        check_pct("path", segment)?;
        if !is_valid_segment(segment) {
            return Err(UriError::InvalidPath {
                value: path_str.to_string(),
            });
        }
    }
    // "/" alone is valid (segment-nz is optional); "/…" needs a non-empty first segment
    if segments.len() > 1 && segments[0].is_empty() {
        return Err(UriError::InvalidPath {
            value: path_str.to_string(),
        });
    }
    let segments: Vec<String> = if segments == [""] {
        Vec::new()
    } else {
        segments.iter().map(|s| s.to_string()).collect()
    };
    Ok(Path::Absolute(segments))
}

/// Splits `rest` into segments and validates each as *pchar, building `path`.
fn parse_path_segments(
    component: &'static str,
    rest: &str,
    path: fn(Vec<String>) -> Path,
) -> Result<Path, UriError> {
    let segments = split_path_segments(rest);
    for segment in &segments {
        check_pct(component, segment)?;
        if !is_valid_segment(segment) {
            return Err(UriError::InvalidPath {
                value: rest.to_string(),
            });
        }
    }
    Ok(path(segments.iter().map(|s| s.to_string()).collect()))
}

/// authority = [ userinfo "@" ] host [ ":" port ].
fn parse_authority(input: &str) -> Result<Authority, UriError> {
    if !has_only_valid_pct(input) {
        return Err(UriError::InvalidPctEncoded {
            component: "authority",
            value: input.to_string(),
        });
    }
    let (userinfo, host_port) = split_userinfo(input);
    if let Some(userinfo) = userinfo {
        if !is_valid_userinfo(userinfo) {
            return Err(UriError::InvalidUserinfo {
                value: userinfo.to_string(),
            });
        }
    }
    // IP-literal hosts carry their port after the closing bracket
    if let Some(bracket_end) = host_port.find(']') {
        if !host_port.starts_with('[') {
            return Err(UriError::InvalidAuthority {
                value: input.to_string(),
            });
        }
        let literal = &host_port[1..bracket_end];
        let after = &host_port[bracket_end + 1..];
        let (port, host) = if let Some(port) = after.strip_prefix(':') {
            (Some(port), literal)
        } else if after.is_empty() {
            (None, literal)
        } else {
            return Err(UriError::InvalidAuthority {
                value: input.to_string(),
            });
        };
        if let Some(port) = port {
            if !is_valid_port(port) {
                return Err(UriError::InvalidPort {
                    value: port.to_string(),
                });
            }
        }
        let host = parse_ip_literal(host)?;
        return Ok(Authority {
            userinfo: userinfo.map(str::to_string),
            host,
            port: port.map(str::to_string),
        });
    }
    if host_port.contains('[') || host_port.contains(']') {
        return Err(UriError::InvalidAuthority {
            value: input.to_string(),
        });
    }
    let (host_str, port) = split_port(host_port);
    if let Some(port) = port {
        if !is_valid_port(port) {
            return Err(UriError::InvalidPort {
                value: port.to_string(),
            });
        }
    }
    let host = parse_host(host_str)?;
    Ok(Authority {
        userinfo: userinfo.map(str::to_string),
        host,
        port: port.map(str::to_string),
    })
}

/// host = IP-literal / IPv4address / reg-name.
fn parse_host(input: &str) -> Result<Host, UriError> {
    if is_valid_ipv4(input) {
        return Ok(Host::Ipv4(Ipv4Address::parse(input).expect("ipv4 checked")));
    }
    if !is_valid_reg_name(input) {
        // digits-and-dots but not a valid dec-octet quad -> still a reg-name
        // unless it contains other invalid chars; reg-name allows digits/dots
        if input
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-')
        {
            return Ok(Host::RegName(input.to_string()));
        }
        return Err(UriError::InvalidHost {
            value: input.to_string(),
        });
    }
    Ok(Host::RegName(input.to_string()))
}

/// The bracketed IP-literal content: IPv6address (with optional zone) or IPvFuture.
fn parse_ip_literal(input: &str) -> Result<Host, UriError> {
    if let Some(ipv6) = Ipv6Address::parse(input) {
        return Ok(Host::IpLiteral(IpLiteral::Ipv6(ipv6)));
    }
    if is_valid_ipv_future(input) {
        return Ok(Host::IpLiteral(IpLiteral::IpvFuture(input.to_string())));
    }
    if input
        .chars()
        .all(|c| c.is_ascii_hexdigit() || c == ':' || c == '.')
    {
        return Err(UriError::InvalidIpv6Address {
            value: input.to_string(),
        });
    }
    Err(UriError::InvalidIpLiteral {
        value: input.to_string(),
    })
}

/// Every "%" must start a valid "%HH" triple; otherwise the component is rejected.
fn check_pct(component: &'static str, value: &str) -> Result<(), UriError> {
    if !has_only_valid_pct(value) {
        return Err(UriError::InvalidPctEncoded {
            component,
            value: value.to_string(),
        });
    }
    Ok(())
}

/// Percent-decodes a component value into raw bytes (`%HH` -> byte; other chars
/// passed through as their ASCII/UTF-8 bytes).
pub fn percent_decode(value: &str) -> Result<Vec<u8>, UriError> {
    check_pct("percent-decode input", value)?;
    let bytes = value.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            let hex = std::str::from_utf8(&bytes[i + 1..i + 3]).expect("hexdigits checked");
            out.push(u8::from_str_radix(hex, 16).expect("hexdigits checked"));
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    Ok(out)
}

/// Percent-decodes into a String (UTF-8 lossy).
pub fn percent_decode_str(value: &str) -> Result<String, UriError> {
    Ok(String::from_utf8_lossy(&percent_decode(value)?).into_owned())
}

/// Splits an absolute URI's query into `k=v` pairs (section 3.4 convention:
/// split on "&", then on the first "="), percent-decoding keys and values.
/// Returns `None` when the URI has no query.
pub fn query_pairs(uri: &Uri) -> Result<Option<Vec<(String, String)>>, UriError> {
    let Some(query) = &uri.query else {
        return Ok(None);
    };
    let mut pairs = Vec::new();
    for pair in query.split('&').filter(|p| !p.is_empty()) {
        let (key, value) = match pair.split_once('=') {
            Some((k, v)) => (k, v),
            None => (pair, ""),
        };
        pairs.push((percent_decode_str(key)?, percent_decode_str(value)?));
    }
    Ok(Some(pairs))
}
