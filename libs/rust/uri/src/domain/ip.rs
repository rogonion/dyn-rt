//! The IP side of `host`: IP-literal = "[" ( IPv6address / IPvFuture ) "]",
//! and IPv4address. IPv6 follows RFC 4291 section 2.2 (hextets, one "::"
//! compression, optional trailing IPv4) plus the RFC 6874 "%25zone" suffix.

use super::grammar::{
    is_valid_hextet, is_valid_ipv_future, is_valid_ipv4, is_valid_zone_id, split_groups,
    split_ipv6_compression, split_zone,
};

/// IP-literal = "[" ( IPv6address / IPvFuture ) "]".
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum IpLiteral {
    Ipv6(Ipv6Address),
    IpvFuture(String),
}

/// IPv4address: four dec-octets.
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Ipv4Address {
    pub octets: [u8; 4],
}

/// IPv6address (RFC 4291 section 2.2) with the `::` compression resolved into 8
/// hextets, plus the optional RFC 6874 zone id (without the "%25" prefix).
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Ipv6Address {
    pub groups: [u16; 8],
    pub zone: Option<String>,
}

impl Ipv4Address {
    /// Parses a dotted-quad IPv4address into octets; `None` when an octet is
    /// out of range or the shape is wrong.
    pub fn parse(value: &str) -> Option<Self> {
        if !is_valid_ipv4(value) {
            return None;
        }
        let octets: Vec<u8> = value
            .split('.')
            .map(|o| o.parse::<u8>().expect("dec-octet"))
            .collect();
        Some(Ipv4Address {
            octets: [octets[0], octets[1], octets[2], octets[3]],
        })
    }

    /// Renders the dotted-quad form.
    pub fn to_uri_string(&self) -> String {
        format!(
            "{}.{}.{}.{}",
            self.octets[0], self.octets[1], self.octets[2], self.octets[3]
        )
    }
}

impl Ipv6Address {
    /// Parses an IPv6address (RFC 4291 section 2.2, with the RFC 6874 "%25zone"
    /// suffix): hextets, at most one "::" compression, optional trailing IPv4
    /// (counts as two hextets). Returns `None` when malformed.
    pub fn parse(value: &str) -> Option<Self> {
        // zone id first: the address itself cannot contain '%'
        let (addr, zone) = split_zone(value);
        if addr.contains('%') {
            return None;
        }
        if let Some(zone) = zone {
            if !is_valid_zone_id(zone) {
                return None;
            }
        }
        let (left, right) = split_ipv6_compression(addr);
        if let Some(right) = &right {
            if right.contains("::") {
                return None;
            }
        }
        // parse one side into hextets; a trailing IPv4 group counts as two
        let parse_side = |side: &str| -> Option<Vec<u16>> {
            if side.is_empty() {
                return Some(Vec::new());
            }
            let groups = split_groups(side);
            let mut out: Vec<u16> = Vec::new();
            for (i, group) in groups.iter().enumerate() {
                let is_last = i == groups.len() - 1;
                if is_last && is_valid_ipv4(group) {
                    let ipv4 = Ipv4Address::parse(group).expect("dec-octets checked");
                    out.push((u16::from(ipv4.octets[0]) << 8) | u16::from(ipv4.octets[1]));
                    out.push((u16::from(ipv4.octets[2]) << 8) | u16::from(ipv4.octets[3]));
                } else if is_valid_hextet(group) {
                    out.push(u16::from_str_radix(group, 16).expect("hextet checked"));
                } else {
                    return None;
                }
            }
            Some(out)
        };
        let left_groups = parse_side(&left)?;
        let right_groups = match &right {
            Some(right) => parse_side(right)?,
            None => Vec::new(),
        };
        let mut groups: [u16; 8] = [0; 8];
        match &right {
            // with "::": explicit groups must total at most 7 ("::" stands for
            // one or more zero groups)
            Some(_) => {
                let total = left_groups.len() + right_groups.len();
                if total > 7 {
                    return None;
                }
                let zeros = 8 - total;
                for (i, g) in left_groups.iter().enumerate() {
                    groups[i] = *g;
                }
                for (i, g) in right_groups.iter().enumerate() {
                    groups[left_groups.len() + zeros + i] = *g;
                }
            }
            // without "::": exactly 8 hextets (an IPv4 tail counts as two)
            None => {
                if left_groups.len() != 8 {
                    return None;
                }
                groups.copy_from_slice(&left_groups);
            }
        }
        Some(Ipv6Address {
            groups,
            zone: zone.map(str::to_string),
        })
    }

    /// Renders the canonical compressed form (RFC 4291 section 2.2: "::" for
    /// the longest zero run, at least two groups, first on ties), lowercase
    /// hex, plus the "%25zone" suffix when present.
    pub fn to_uri_string(&self) -> String {
        let mut out = String::new();
        // longest run of zero groups (length >= 2), first on ties
        let mut best_start = 0;
        let mut best_len = 0;
        let mut i = 0;
        while i < 8 {
            if self.groups[i] == 0 {
                let start = i;
                while i < 8 && self.groups[i] == 0 {
                    i += 1;
                }
                let len = i - start;
                if len > best_len {
                    best_start = start;
                    best_len = len;
                }
            } else {
                i += 1;
            }
        }
        let compress = best_len >= 2;
        let mut i = 0;
        while i < 8 {
            if compress && i == best_start {
                out.push_str("::");
                i += best_len;
                continue;
            }
            if i > 0 && !out.ends_with("::") {
                out.push(':');
            }
            out.push_str(&format!("{:x}", self.groups[i]));
            i += 1;
        }
        if let Some(zone) = &self.zone {
            out.push_str("%25");
            out.push_str(zone);
        }
        out
    }
}

/// Whether `input` is a valid bracketed IP-literal content (IPv6 or IPvFuture).
pub fn is_valid_ip_literal(input: &str) -> bool {
    Ipv6Address::parse(input).is_some() || is_valid_ipv_future(input)
}
