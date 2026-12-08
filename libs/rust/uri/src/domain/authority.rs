//! authority = [ userinfo "@" ] host [ ":" port ], and host = IP-literal /
//! IPv4address / reg-name (section 3.2).

use super::ip::{IpLiteral, Ipv4Address};

/// authority = [ userinfo "@" ] host [ ":" port ]. `port` keeps the raw digits
/// (`*DIGIT` allows empty and values beyond u16; `Some("")` means `host:`).
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Authority {
    pub userinfo: Option<String>,
    pub host: Host,
    pub port: Option<String>,
}

/// host = IP-literal / IPv4address / reg-name.
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Host {
    /// reg-name (the common case; may be empty per the grammar).
    RegName(String),
    /// A dotted-quad IPv4address.
    Ipv4(Ipv4Address),
    /// "[" ( IPv6address / IPvFuture ) "]" (zone id included in the IPv6 case).
    IpLiteral(IpLiteral),
}

impl Host {
    /// Renders the host per its form (IP-literals keep their brackets).
    pub fn to_uri_string(&self) -> String {
        match self {
            Host::RegName(name) => name.clone(),
            Host::Ipv4(ipv4) => ipv4.to_uri_string(),
            Host::IpLiteral(literal) => match literal {
                IpLiteral::Ipv6(ipv6) => format!("[{}]", ipv6.to_uri_string()),
                IpLiteral::IpvFuture(future) => format!("[{future}]"),
            },
        }
    }
}

impl Authority {
    /// Renders `userinfo@host:port` (each part only when present).
    pub fn to_uri_string(&self) -> String {
        let mut out = String::new();
        if let Some(userinfo) = &self.userinfo {
            out.push_str(userinfo);
            out.push('@');
        }
        out.push_str(&self.host.to_uri_string());
        if let Some(port) = &self.port {
            out.push(':');
            out.push_str(port);
        }
        out
    }
}
