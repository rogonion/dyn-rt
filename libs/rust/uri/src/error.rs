//! One closed error enum for the uri module (ADR 0002).

use std::fmt;

/// Errors raised while parsing or rendering a URI reference (RFC 3986).
#[derive(Debug)]
#[non_exhaustive]
pub enum UriError {
    /// The scheme does not match `ALPHA *( ALPHA / DIGIT / "+" / "-" / "." )`.
    InvalidScheme { value: String },
    /// The fragment contains characters outside `pchar / "/" / "?"`.
    InvalidFragment { value: String },
    /// The query contains characters outside `pchar / "/" / "?"`.
    InvalidQuery { value: String },
    /// The authority is malformed (userinfo/host/port split or charset).
    InvalidAuthority { value: String },
    /// The userinfo contains characters outside `unreserved / pct-encoded / sub-delims / ":"`.
    InvalidUserinfo { value: String },
    /// The host is neither a valid IP-literal, IPv4address nor reg-name.
    InvalidHost { value: String },
    /// Looks like an IPv4address but an octet is out of range.
    InvalidIpv4Address { value: String },
    /// The bracketed IP-literal is neither a valid IPv6address nor IPvFuture.
    InvalidIpLiteral { value: String },
    /// The IPv6 address is malformed (hextets, `::` compression, IPv4 tail, zone).
    InvalidIpv6Address { value: String },
    /// The IPvFuture (`v…`) literal is malformed.
    InvalidIpFuture { value: String },
    /// The port is not `*DIGIT`.
    InvalidPort { value: String },
    /// A path segment contains characters outside `pchar`, or the path form
    /// is invalid (e.g. a relative path-noscheme whose first segment has `:`).
    InvalidPath { value: String },
    /// A `%` that is not followed by two HEXDIG in `component`.
    InvalidPctEncoded {
        component: &'static str,
        value: String,
    },
    /// An underlying adapter failed.
    Adapter(Box<dyn std::error::Error>),
}

impl fmt::Display for UriError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            UriError::InvalidScheme { value } => write!(f, "invalid scheme: {value:?}"),
            UriError::InvalidFragment { value } => write!(f, "invalid fragment: {value:?}"),
            UriError::InvalidQuery { value } => write!(f, "invalid query: {value:?}"),
            UriError::InvalidAuthority { value } => write!(f, "invalid authority: {value:?}"),
            UriError::InvalidUserinfo { value } => write!(f, "invalid userinfo: {value:?}"),
            UriError::InvalidHost { value } => write!(f, "invalid host: {value:?}"),
            UriError::InvalidIpv4Address { value } => {
                write!(
                    f,
                    "invalid IPv4 address (dec-octet out of range): {value:?}"
                )
            }
            UriError::InvalidIpLiteral { value } => write!(f, "invalid IP-literal: {value:?}"),
            UriError::InvalidIpv6Address { value } => write!(f, "invalid IPv6 address: {value:?}"),
            UriError::InvalidIpFuture { value } => write!(f, "invalid IPvFuture: {value:?}"),
            UriError::InvalidPort { value } => write!(f, "invalid port (not *DIGIT): {value:?}"),
            UriError::InvalidPath { value } => write!(f, "invalid path: {value:?}"),
            UriError::InvalidPctEncoded { component, value } => {
                write!(f, "invalid pct-encoded in {component}: {value:?}")
            }
            UriError::Adapter(err) => write!(f, "uri adapter failed: {err}"),
        }
    }
}

impl std::error::Error for UriError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            UriError::Adapter(err) => Some(err.as_ref()),
            _ => None,
        }
    }
}
