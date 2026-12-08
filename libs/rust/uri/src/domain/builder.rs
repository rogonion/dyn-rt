//! The validating builder for absolute URIs — the construction side of the
//! tree (the analog of rendering via `to_uri_string()`): each setter validates
//! its part with the grammar validators and records the first error; `build()`
//! composes the tree, and `build()`-then-`to_uri_string()`-then-`parse`
//! round-trips by construction.

use super::authority::{Authority, Host};
use super::grammar::{
    is_valid_fragment_value, is_valid_port, is_valid_query_key, is_valid_reg_name, is_valid_scheme,
    is_valid_segment, is_valid_userinfo,
};
use super::ip::{IpLiteral, Ipv4Address, Ipv6Address};
use super::path::Path;
use super::reference::Uri;
use crate::error::UriError;

impl Uri {
    /// Starts a validating builder for an absolute URI.
    pub fn builder() -> UriBuilder {
        UriBuilder::default()
    }
}

/// Validating builder for an absolute [`Uri`]. Setters record the first
/// grammar error; `build()` returns it, or the composed tree.
#[derive(Debug)]
pub struct UriBuilder {
    scheme: Option<String>,
    userinfo: Option<String>,
    host: Option<Host>,
    port: Option<String>,
    path: Path,
    query_pairs: Vec<(String, String)>,
    fragment: Option<String>,
    error: Option<UriError>,
}

impl Default for UriBuilder {
    fn default() -> Self {
        UriBuilder {
            scheme: None,
            userinfo: None,
            host: None,
            port: None,
            path: Path::Empty,
            query_pairs: Vec::new(),
            fragment: None,
            error: None,
        }
    }
}

impl UriBuilder {
    fn fail(&mut self, err: UriError) {
        if self.error.is_none() {
            self.error = Some(err);
        }
    }

    /// scheme = ALPHA *( ALPHA / DIGIT / "+" / "-" / "." ). Required.
    pub fn scheme(mut self, scheme: &str) -> Self {
        if is_valid_scheme(scheme) {
            self.scheme = Some(scheme.to_string());
        } else {
            self.fail(UriError::InvalidScheme {
                value: scheme.to_string(),
            });
        }
        self
    }

    /// A reg-name host (validated; an all-digit/dot quad that is a valid
    /// IPv4address becomes `Host::Ipv4`).
    pub fn authority_host(mut self, host: &str) -> Self {
        if let Some(ipv4) = Ipv4Address::parse(host) {
            self.host = Some(Host::Ipv4(ipv4));
        } else if is_valid_reg_name(host) {
            self.host = Some(Host::RegName(host.to_string()));
        } else {
            self.fail(UriError::InvalidHost {
                value: host.to_string(),
            });
        }
        self
    }

    /// An explicit IPv4 host.
    pub fn ipv4(mut self, octets: [u8; 4]) -> Self {
        self.host = Some(Host::Ipv4(Ipv4Address { octets }));
        self
    }

    /// An explicit IPv6 host (8 hextets + optional RFC 6874 zone id).
    pub fn ipv6(mut self, groups: [u16; 8], zone: Option<&str>) -> Self {
        self.host = Some(Host::IpLiteral(IpLiteral::Ipv6(Ipv6Address {
            groups,
            zone: zone.map(str::to_string),
        })));
        self
    }

    /// An IPv6 host parsed from its text form.
    pub fn ipv6_str(mut self, text: &str) -> Self {
        match Ipv6Address::parse(text) {
            Some(ipv6) => {
                self.host = Some(Host::IpLiteral(IpLiteral::Ipv6(ipv6)));
            }
            None => self.fail(UriError::InvalidIpv6Address {
                value: text.to_string(),
            }),
        }
        self
    }

    /// userinfo (validated; requires a host).
    pub fn userinfo(mut self, userinfo: &str) -> Self {
        if is_valid_userinfo(userinfo) {
            self.userinfo = Some(userinfo.to_string());
        } else {
            self.fail(UriError::InvalidUserinfo {
                value: userinfo.to_string(),
            });
        }
        self
    }

    /// port: digits (a u16 is always fine; raw strings validated as *DIGIT).
    pub fn port(mut self, port: u16) -> Self {
        self.port = Some(port.to_string());
        self
    }

    /// port as a raw digit string (validated as *DIGIT).
    pub fn port_str(mut self, port: &str) -> Self {
        if is_valid_port(port) {
            self.port = Some(port.to_string());
        } else {
            self.fail(UriError::InvalidPort {
                value: port.to_string(),
            });
        }
        self
    }

    /// Path segments (each validated as *pchar). With an authority the path is
    /// path-abempty; without one it is path-rootless.
    pub fn path_segments(mut self, segments: &[&str]) -> Self {
        for segment in segments {
            if !is_valid_segment(segment) {
                self.fail(UriError::InvalidPath {
                    value: segments.join("/"),
                });
                return self;
            }
        }
        let owned: Vec<String> = segments.iter().map(|s| s.to_string()).collect();
        self.path = if self.host.is_some() {
            Path::Abempty(owned)
        } else {
            Path::Rootless(owned)
        };
        self
    }

    /// Adds one query pair (key validated; key/value are pct-encoded on render
    /// where the query charset disallows the char, so pairs stay unambiguous).
    pub fn query_param(mut self, key: &str, value: &str) -> Self {
        if !is_valid_query_key(key) {
            self.fail(UriError::InvalidQuery {
                value: format!("{key}={value}"),
            });
            return self;
        }
        self.query_pairs.push((key.to_string(), value.to_string()));
        self
    }

    /// The fragment (validated as pchar / "/" / "?"; other chars pct-encoded).
    pub fn fragment(mut self, fragment: &str) -> Self {
        if is_valid_fragment_value(fragment) {
            self.fragment = Some(fragment.to_string());
        } else {
            self.fragment = Some(pct_encode(fragment, FRAGMENT_KEEP));
        }
        self
    }

    /// Composes the tree, or returns the first recorded grammar error.
    pub fn build(self) -> Result<Uri, UriError> {
        if let Some(err) = self.error {
            return Err(err);
        }
        let Some(scheme) = self.scheme else {
            return Err(UriError::InvalidScheme {
                value: String::new(),
            });
        };
        let authority = match (&self.userinfo, &self.host, &self.port) {
            (None, None, None) => None,
            (userinfo, Some(host), port) => Some(Authority {
                userinfo: userinfo.clone(),
                host: host.clone(),
                port: port.clone(),
            }),
            (userinfo, host, port) => {
                return Err(UriError::InvalidAuthority {
                    value: format!("{userinfo:?}@{host:?}:{port:?}"),
                });
            }
        };
        let query = if self.query_pairs.is_empty() {
            None
        } else {
            Some(
                self.query_pairs
                    .iter()
                    .map(|(k, v)| {
                        format!(
                            "{}={}",
                            pct_encode(k, QUERY_KEEP),
                            pct_encode(v, QUERY_KEEP)
                        )
                    })
                    .collect::<Vec<_>>()
                    .join("&"),
            )
        };
        Ok(Uri {
            scheme,
            authority,
            path: self.path,
            query,
            fragment: self.fragment,
        })
    }
}

/// pct-encodes every byte that is not unreserved (`ALPHA / DIGIT / - . _ ~`)
/// and not in `keep` — uppercase hex per RFC 3986 section 6.2.2.2.
fn pct_encode(value: &str, keep: &str) -> String {
    let mut out = String::new();
    for byte in value.bytes() {
        let c = byte as char;
        if c.is_ascii_alphanumeric() || "-._~".contains(c) || keep.contains(c) {
            out.push(c);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

/// Chars kept raw in a query key/value: pchar + "/" + "?", minus the pair
/// separators "&" and "=" (those get encoded so pairs stay unambiguous).
const QUERY_KEEP: &str = ":@!$'()*+,;/?";

/// Chars kept raw in a fragment: pchar + "/" + "?".
const FRAGMENT_KEEP: &str = ":@!$&'()*+,;=/?";
