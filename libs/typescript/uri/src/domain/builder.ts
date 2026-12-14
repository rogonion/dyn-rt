//! The validating builder for absolute URIs — the construction side of the
//! tree (the analog of rendering via `to_uri_string()`): each setter
//! validates its part with the grammar validators and records the first
//! error; `build()` composes the tree (or throws the recorded `UriError`),
//! and build -> render -> parse round-trips by construction. Port of
//! libs/rust/uri/src/domain/builder.rs.
//!
//! TS adaptation: `Uri::builder()` becomes the `uriBuilder()` factory
//! returning a `UriBuilder`; setters stay chainable (`this`), and `build()`
//! returns `Uri` or throws `UriError` (Rust `Result<Uri, UriError>`).

import type { Authority, Host } from "./authority.ts";
import { debugStr } from "../error.ts";
import { UriError } from "../error.ts";
import { isAsciiAlphanumeric, isValidFragmentValue, isValidPort, isValidQueryKey, isValidRegName, isValidScheme, isValidSegment, isValidUserinfo } from "./grammar.ts";
import type { Path } from "./path.ts";
import type { Uri } from "./reference.ts";
import { Ipv4Address, Ipv6Address } from "./ip.ts";
import type { IpLiteral } from "./ip.ts";

/** Starts a validating builder for an absolute URI (Rust `Uri::builder()`). */
export function uriBuilder(): UriBuilder {
  return new UriBuilder();
}

/**
 * Validating builder for an absolute `Uri`. Setters record the first grammar
 * error; `build()` throws it, or returns the composed tree.
 */
export class UriBuilder {
  private schemeValue: string | undefined;
  private userinfoValue: string | undefined;
  private hostValue: Host | undefined;
  private portValue: string | undefined;
  private path: Path = "Empty";
  private queryPairs: [string, string][] = [];
  private fragmentValue: string | undefined;
  private error: UriError | undefined;

  /** Records the first error (later setters cannot clear it). */
  private fail(err: UriError): void {
    if (this.error === undefined) {
      this.error = err;
    }
  }

  /** scheme = ALPHA *( ALPHA / DIGIT / "+" / "-" / "." ). Required. */
  scheme(scheme: string): this {
    if (isValidScheme(scheme)) {
      this.schemeValue = scheme;
    } else {
      this.fail(new UriError("InvalidScheme", { value: scheme }));
    }
    return this;
  }

  /**
   * A reg-name host (validated; an all-digit/dot quad that is a valid
   * IPv4address becomes `Host::Ipv4`).
   */
  authorityHost(host: string): this {
    const ipv4 = Ipv4Address.parse(host);
    if (ipv4 !== undefined) {
      this.hostValue = { Ipv4: ipv4 };
    } else if (isValidRegName(host)) {
      this.hostValue = { RegName: host };
    } else {
      this.fail(new UriError("InvalidHost", { value: host }));
    }
    return this;
  }

  /** An explicit IPv4 host. */
  ipv4(octets: number[]): this {
    this.hostValue = { Ipv4: new Ipv4Address([...octets]) };
    return this;
  }

  /** An explicit IPv6 host (8 hextets + optional RFC 6874 zone id). */
  ipv6(groups: number[], zone?: string): this {
    this.hostValue = { IpLiteral: { Ipv6: new Ipv6Address([...groups], zone ?? null) } satisfies IpLiteral };
    return this;
  }

  /** An IPv6 host parsed from its text form. */
  ipv6Str(text: string): this {
    const ipv6 = Ipv6Address.parse(text);
    if (ipv6 !== undefined) {
      this.hostValue = { IpLiteral: { Ipv6: ipv6 } };
    } else {
      this.fail(new UriError("InvalidIpv6Address", { value: text }));
    }
    return this;
  }

  /** userinfo (validated; requires a host). */
  userinfo(userinfo: string): this {
    if (isValidUserinfo(userinfo)) {
      this.userinfoValue = userinfo;
    } else {
      this.fail(new UriError("InvalidUserinfo", { value: userinfo }));
    }
    return this;
  }

  /** port: digits (a u16 is always fine; raw strings validated as *DIGIT). */
  port(port: number): this {
    this.portValue = String(port);
    return this;
  }

  /** port as a raw digit string (validated as *DIGIT). */
  portStr(port: string): this {
    if (isValidPort(port)) {
      this.portValue = port;
    } else {
      this.fail(new UriError("InvalidPort", { value: port }));
    }
    return this;
  }

  /**
   * Path segments (each validated as *pchar). With an authority the path
   * is path-abempty; without one it is path-rootless.
   */
  pathSegments(segments: readonly string[]): this {
    for (const segment of segments) {
      if (!isValidSegment(segment)) {
        this.fail(new UriError("InvalidPath", { value: segments.join("/") }));
        return this;
      }
    }
    const owned = [...segments];
    this.path = this.hostValue !== undefined ? { Abempty: owned } : { Rootless: owned };
    return this;
  }

  /**
   * Adds one query pair (key validated; key/value are pct-encoded on render
   * where the query charset disallows the char, so pairs stay unambiguous).
   */
  queryParam(key: string, value: string): this {
    if (!isValidQueryKey(key)) {
      this.fail(new UriError("InvalidQuery", { value: `${key}=${value}` }));
      return this;
    }
    this.queryPairs.push([key, value]);
    return this;
  }

  /** The fragment (validated as pchar / "/" / "?"; other chars pct-encoded). */
  fragment(fragment: string): this {
    if (isValidFragmentValue(fragment)) {
      this.fragmentValue = fragment;
    } else {
      this.fragmentValue = pctEncode(fragment, FRAGMENT_KEEP);
    }
    return this;
  }

  /** Composes the tree, or throws the first recorded grammar error. */
  build(): Uri {
    if (this.error !== undefined) {
      throw this.error;
    }
    if (this.schemeValue === undefined) {
      throw new UriError("InvalidScheme", { value: "" });
    }
    let authority: Authority | null;
    if (this.userinfoValue === undefined && this.hostValue === undefined && this.portValue === undefined) {
      authority = null;
    } else if (this.hostValue !== undefined) {
      authority = {
        userinfo: this.userinfoValue ?? null,
        host: this.hostValue,
        port: this.portValue ?? null,
      };
    } else {
      // Rust formats the three Options with Debug: `Some("u")@None:None`
      throw new UriError("InvalidAuthority", {
        value: `${debugOptionStr(this.userinfoValue)}@${debugOptionHost(this.hostValue)}:${debugOptionStr(this.portValue)}`,
      });
    }
    const query = this.queryPairs.length === 0 ? null : this.queryPairs.map(([k, v]) => `${pctEncode(k, QUERY_KEEP)}=${pctEncode(v, QUERY_KEEP)}`).join("&");
    return {
      scheme: this.schemeValue,
      authority,
      path: this.path,
      query,
      fragment: this.fragmentValue ?? null,
    };
  }
}

/** Rust `Debug` for `Option<String>`: `Some("u")` / `None`. */
function debugOptionStr(value: string | undefined): string {
  return value === undefined ? "None" : `Some(${debugStr(value)})`;
}

/** Rust `Debug` for `Option<Host>` (derive): `None` / `Some(RegName("h"))` / ... */
function debugOptionHost(host: Host | undefined): string {
  if (host === undefined) {
    return "None";
  }
  if ("RegName" in host) {
    return `Some(RegName(${debugStr(host.RegName)}))`;
  }
  if ("Ipv4" in host) {
    return `Some(Ipv4(Ipv4Address { octets: [${host.Ipv4.octets.join(", ")}] }))`;
  }
  const literal = host.IpLiteral;
  if ("Ipv6" in literal) {
    const zone = literal.Ipv6.zone === null ? "None" : `Some(${debugStr(literal.Ipv6.zone)})`;
    return `Some(IpLiteral(Ipv6(Ipv6Address { groups: [${literal.Ipv6.groups.join(", ")}], zone: ${zone} })))`;
  }
  return `Some(IpLiteral(IpFuture(${debugStr(literal.IpvFuture)})))`;
}

/**
 * pct-encodes every UTF-8 byte that is not unreserved (`ALPHA / DIGIT / - . _ ~`)
 * and not in `keep` — uppercase hex per RFC 3986 section 6.2.2.2. Port of
 * the Rust `pct_encode` (which iterates the string's UTF-8 bytes).
 */
export function pctEncode(value: string, keep: string): string {
  let out = "";
  for (const byte of new TextEncoder().encode(value)) {
    // Rust iterates the string's bytes and tests `byte as char` against the
    // ASCII classes — a byte >= 0x80 fails every ASCII check below and is
    // always encoded.
    const c = String.fromCharCode(byte);
    if (isAsciiAlphanumeric(c) || "-._~".includes(c) || keep.includes(c)) {
      out += c;
    } else {
      out += `%${byte.toString(16).toUpperCase().padStart(2, "0")}`;
    }
  }
  return out;
}

/** Chars kept raw in a query key/value: pchar + "/" + "?", minus the pair separators "&" and "=" (those get encoded so pairs stay unambiguous). */
export const QUERY_KEEP = ":@!$'()*+,;/?";

/** Chars kept raw in a fragment: pchar + "/" + "?". */
export const FRAGMENT_KEEP = ":@!$&'()*+,;=/?";
