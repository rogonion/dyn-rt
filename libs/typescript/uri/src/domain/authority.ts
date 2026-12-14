//! authority = [ userinfo "@" ] host [ ":" port ], and host = IP-literal /
//! IPv4address / reg-name (section 3.2) — port of
//! libs/rust/uri/src/domain/authority.rs.
//!
//! TS adaptation: `Authority` is an interface and `Host` a tagged union whose
//! JSON serialization matches the Rust serde derive (`{"RegName": "..."}`,
//! `{"Ipv4": {"octets": [...]}}`, `{"IpLiteral": {"Ipv6" | "IpvFuture": ...}}`).
//! Rust `Option<String>` fields serialize as `null`, so the tree uses
//! `string | null` (not `| undefined`, which `JSON.stringify` would drop).

import type { IpLiteral } from "./ip.ts";
import { Ipv4Address } from "./ip.ts";

/** authority = [ userinfo "@" ] host [ ":" port ]. `port` keeps the raw digits (`*DIGIT` allows empty and values beyond u16; `""` means `host:`). */
export interface Authority {
  userinfo: string | null;
  host: Host;
  port: string | null;
}

/** host = IP-literal / IPv4address / reg-name. */
export type Host = { RegName: string } | { Ipv4: Ipv4Address } | { IpLiteral: IpLiteral };

/** Renders the host per its form (IP-literals keep their brackets). Port of `Host::to_uri_string`. */
export function hostToUriString(host: Host): string {
  if ("RegName" in host) {
    return host.RegName;
  }
  if ("Ipv4" in host) {
    return host.Ipv4.toUriString();
  }
  const literal = host.IpLiteral;
  if ("Ipv6" in literal) {
    return `[${literal.Ipv6.toUriString()}]`;
  }
  return `[${literal.IpvFuture}]`;
}

/** Renders `userinfo@host:port` (each part only when present). Port of `Authority::to_uri_string`. */
export function authorityToUriString(authority: Authority): string {
  let out = "";
  if (authority.userinfo !== null) {
    out += authority.userinfo;
    out += "@";
  }
  out += hostToUriString(authority.host);
  if (authority.port !== null) {
    out += ":";
    out += authority.port;
  }
  return out;
}
