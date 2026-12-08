//! The RFC 3986 grammar as named single-purpose regexes (section 2/3, plus
//! RFC 4291 for IPv6 and RFC 6874 for zone ids) with validator and splitter
//! functions. ADR 0005: tokenizing/splitting uses these named regexes applied
//! in an explicit ordered sequence — no handwritten char-by-char loops, no
//! regex golf.

use std::sync::LazyLock;

use regex::Regex;

// --- named grammar regexes (RFC 3986 section 2/3 + RFC 4291 + RFC 6874) ------

/// scheme = ALPHA *( ALPHA / DIGIT / "+" / "-" / "." ), anchored (validator).
static RE_SCHEME_VALID: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[A-Za-z][A-Za-z0-9+.\-]*$").expect("scheme regex"));

/// The scheme prefix of an absolute URI, captured: `^(scheme):`.
static RE_SCHEME_PREFIX: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^([A-Za-z][A-Za-z0-9+.\-]*):").expect("scheme prefix regex"));

/// userinfo = *( unreserved / pct-encoded / sub-delims / ":" ).
static RE_USERINFO_VALID: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^(?:[A-Za-z0-9\-._~!$&'()*+,;=:]|%[0-9A-Fa-f]{2})*$").expect("userinfo regex")
});

/// reg-name = *( unreserved / pct-encoded / sub-delims ).
static RE_REG_NAME_VALID: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^(?:[A-Za-z0-9\-._~!$&'()*+,;=]|%[0-9A-Fa-f]{2})*$").expect("reg-name regex")
});

/// port = *DIGIT.
static RE_PORT_VALID: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[0-9]*$").expect("port regex"));

/// One dec-octet (0-255, no leading zeros): DIGIT / %x31-39 DIGIT / "1" 2DIGIT
/// / "2" %x30-34 DIGIT / "25" %x30-35.
static RE_DEC_OCTET: &str = r"(?:[0-9]|[1-9][0-9]|1[0-9]{2}|2[0-4][0-9]|25[0-5])";

/// IPv4address = dec-octet "." dec-octet "." dec-octet "." dec-octet.
static RE_IPV4_VALID: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(&format!("^{RE_DEC_OCTET}(?:\\.{RE_DEC_OCTET}){{3}}$")).expect("ipv4 regex")
});

/// One IPv6 hextet: 1*4HEXDIG.
static RE_HEXTET_VALID: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[0-9A-Fa-f]{1,4}$").expect("hextet regex"));

/// IPvFuture = "v" 1*HEXDIG "." 1*( unreserved / sub-delims / ":" ).
static RE_IPV_FUTURE_VALID: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^[vV][0-9A-Fa-f]+\.(?:[A-Za-z0-9\-._~!$&'()*+,;=:]|%[0-9A-Fa-f]{2})+$")
        .expect("ipvfuture regex")
});

/// ZoneID (RFC 6874), without the leading "%25": 1*( unreserved / pct-encoded ).
static RE_ZONE_ID_VALID: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^(?:[A-Za-z0-9\-._~]|%[0-9A-Fa-f]{2})+$").expect("zone-id regex")
});

/// segment = *pchar, where pchar = unreserved / pct-encoded / sub-delims / ":" / "@".
static RE_SEGMENT_VALID: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^(?:[A-Za-z0-9\-._~!$&'()*+,;=:@]|%[0-9A-Fa-f]{2})*$").expect("segment regex")
});

/// segment-nz-nc = 1*( unreserved / pct-encoded / sub-delims / "@" ) — the first
/// segment of a relative path-noscheme (no ":" allowed).
static RE_SEGMENT_NZ_NC_VALID: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^(?:[A-Za-z0-9\-._~!$&'()*+,;=@]|%[0-9A-Fa-f]{2})+$").expect("segment-nz-nc regex")
});

/// query / fragment = *( pchar / "/" / "?" ).
static RE_QUERY_OR_FRAGMENT_VALID: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^(?:[A-Za-z0-9\-._~!$&'()*+,;=:@/?]|%[0-9A-Fa-f]{2})*$")
        .expect("query/fragment regex")
});

/// A query-pair key (builder): 1*( unreserved / sub-delims / pct-encoded ).
static RE_QUERY_KEY_VALID: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^(?:[A-Za-z0-9\-._~!$&'()*+,;=]|%[0-9A-Fa-f]{2})+$").expect("query key regex")
});

/// A single pct-encoded triple: "%" HEXDIG HEXDIG.
static RE_PCT_ENCODED: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"%[0-9A-Fa-f]{2}").expect("pct-encoded regex"));

/// Any "%" (to count and compare against valid pct-encoded triples).
static RE_PCT_MARK: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"%").expect("pct mark regex"));

// --- splitter regexes (explicit ordered splitting, ADR 0005) -------------------

/// Splits off the fragment at the first "#".
static RE_SPLIT_FRAGMENT: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"#").expect("fragment split"));

/// Splits off the query at the first "?".
static RE_SPLIT_QUERY: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\?").expect("query split"));

/// Splits a path into segments on "/".
static RE_SPLIT_PATH: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"/").expect("path split"));

/// Locates the first "/" separating authority from path.
static RE_SPLIT_AUTHORITY: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"/").expect("authority split"));

/// The "//" prefix introducing an authority.
static RE_AUTHORITY_PREFIX: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^//").expect("authority prefix"));

/// Splits userinfo from host at "@".
static RE_SPLIT_USERINFO: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"@").expect("userinfo split"));

/// Splits host from port at ":" (non-literal hosts cannot contain ":").
static RE_SPLIT_PORT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r":").expect("port split"));

/// Splits IPv6 groups on ":".
static RE_SPLIT_GROUPS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r":").expect("group split"));

/// The IPv6 "::" compression marker.
static RE_IPV6_COMPRESSION: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"::").expect("ipv6 compression"));

/// The RFC 6874 zone-id separator "%25".
static RE_SPLIT_ZONE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"%25").expect("zone split"));

// --- grammar validators (pub so tests and consumers can reuse them) -----------

/// scheme = ALPHA *( ALPHA / DIGIT / "+" / "-" / "." ).
pub fn is_valid_scheme(value: &str) -> bool {
    RE_SCHEME_VALID.is_match(value)
}

/// The byte length of the scheme prefix (`scheme:`) if `input` starts with one.
pub fn scheme_prefix_len(input: &str) -> Option<usize> {
    RE_SCHEME_PREFIX.captures(input).map(|cap| cap[0].len())
}

/// userinfo = *( unreserved / pct-encoded / sub-delims / ":" ).
pub fn is_valid_userinfo(value: &str) -> bool {
    RE_USERINFO_VALID.is_match(value)
}

/// reg-name = *( unreserved / pct-encoded / sub-delims ).
pub fn is_valid_reg_name(value: &str) -> bool {
    RE_REG_NAME_VALID.is_match(value)
}

/// port = *DIGIT (may be empty).
pub fn is_valid_port(value: &str) -> bool {
    RE_PORT_VALID.is_match(value)
}

/// IPv4address = 4 dec-octets (0-255, no leading zeros).
pub fn is_valid_ipv4(value: &str) -> bool {
    RE_IPV4_VALID.is_match(value)
}

/// One IPv6 hextet: 1*4HEXDIG.
pub fn is_valid_hextet(value: &str) -> bool {
    RE_HEXTET_VALID.is_match(value)
}

/// IPvFuture = "v" 1*HEXDIG "." 1*( unreserved / sub-delims / ":" ).
pub fn is_valid_ipv_future(value: &str) -> bool {
    RE_IPV_FUTURE_VALID.is_match(value)
}

/// ZoneID (RFC 6874) without the "%25" prefix.
pub fn is_valid_zone_id(value: &str) -> bool {
    RE_ZONE_ID_VALID.is_match(value)
}

/// segment = *pchar.
pub fn is_valid_segment(value: &str) -> bool {
    RE_SEGMENT_VALID.is_match(value)
}

/// segment-nz-nc (first segment of a relative path-noscheme): non-empty, no ":".
pub fn is_valid_segment_nz_nc(value: &str) -> bool {
    RE_SEGMENT_NZ_NC_VALID.is_match(value)
}

/// query / fragment = *( pchar / "/" / "?" ).
pub fn is_valid_query_or_fragment(value: &str) -> bool {
    RE_QUERY_OR_FRAGMENT_VALID.is_match(value)
}

/// A query-pair key (builder): 1*( unreserved / sub-delims / pct-encoded ).
pub fn is_valid_query_key(value: &str) -> bool {
    RE_QUERY_KEY_VALID.is_match(value)
}

/// A fragment value: same charset as query (pchar / "/" / "?").
pub fn is_valid_fragment_value(value: &str) -> bool {
    is_valid_query_or_fragment(value)
}

/// Whether every "%" in `value` starts a valid pct-encoded triple "%" HEXDIG HEXDIG.
pub fn has_only_valid_pct(value: &str) -> bool {
    RE_PCT_MARK.find_iter(value).count() == RE_PCT_ENCODED.find_iter(value).count()
}

// --- splitter accessors (pub(crate) for the parser and ip.rs) -------------------

pub(crate) fn split_fragment(input: &str) -> (&str, Option<&str>) {
    match RE_SPLIT_FRAGMENT.splitn(input, 2).collect::<Vec<_>>()[..] {
        [rest, fragment] => (rest, Some(fragment)),
        [rest] => (rest, None),
        _ => unreachable!(),
    }
}

pub(crate) fn split_query(input: &str) -> (&str, Option<&str>) {
    match RE_SPLIT_QUERY.splitn(input, 2).collect::<Vec<_>>()[..] {
        [rest, query] => (rest, Some(query)),
        [rest] => (rest, None),
        _ => unreachable!(),
    }
}

pub(crate) fn starts_with_authority(input: &str) -> bool {
    RE_AUTHORITY_PREFIX.is_match(input)
}

pub(crate) fn split_authority_from_path(input: &str) -> (&str, &str) {
    // locate the first '/' with the named regex, then slice (the '/' stays at
    // the start of the returned path)
    match RE_SPLIT_AUTHORITY.find(input) {
        Some(m) => (&input[..m.start()], &input[m.start()..]),
        None => (input, ""),
    }
}

pub(crate) fn split_userinfo(input: &str) -> (Option<&str>, &str) {
    match RE_SPLIT_USERINFO.splitn(input, 2).collect::<Vec<_>>()[..] {
        [userinfo, host_port] => (Some(userinfo), host_port),
        [host_port] => (None, host_port),
        _ => unreachable!(),
    }
}

pub(crate) fn split_port(input: &str) -> (&str, Option<&str>) {
    match RE_SPLIT_PORT.splitn(input, 2).collect::<Vec<_>>()[..] {
        [host, port] => (host, Some(port)),
        [host] => (host, None),
        _ => unreachable!(),
    }
}

pub(crate) fn split_path_segments(path: &str) -> Vec<&str> {
    RE_SPLIT_PATH.split(path).collect()
}

pub(crate) fn split_ipv6_compression(input: &str) -> (String, Option<String>) {
    match RE_IPV6_COMPRESSION.splitn(input, 2).collect::<Vec<_>>()[..] {
        [left, right] => (left.to_string(), Some(right.to_string())),
        [whole] => (whole.to_string(), None),
        _ => unreachable!(),
    }
}

pub(crate) fn split_zone(input: &str) -> (&str, Option<&str>) {
    match RE_SPLIT_ZONE.splitn(input, 2).collect::<Vec<_>>()[..] {
        [addr, zone] => (addr, Some(zone)),
        [addr] => (addr, None),
        _ => unreachable!(),
    }
}

pub(crate) fn split_groups(side: &str) -> Vec<&str> {
    RE_SPLIT_GROUPS.split(side).collect()
}
