//! The parse / render use cases (RFC 3986), port of
//! libs/rust/uri/src/application.rs: `parse` turns a string into the
//! `UriReference` tree with 100% ABNF validation, `render` turns a tree back
//! into its canonical string (section 5.3). The steps follow the grammar in an
//! explicit ordered sequence (ADR 0005), splitting with the named splitter
//! functions in `domain/grammar`. Rust `Result<T, UriError>` -> throw `UriError`;
//! Rust `Option<T>` inside the tree -> `T | null` (JSON) and `| undefined` at
//! the function boundary.

import type { Authority, Host } from "./domain/authority.ts";
import type { IpLiteral } from "./domain/ip.ts";
import { Ipv4Address, Ipv6Address } from "./domain/ip.ts";
import type { Path } from "./domain/path.ts";
import type { Uri, UriReference } from "./domain/reference.ts";
import { uriReferenceToUriString } from "./domain/reference.ts";
import {
  hasOnlyValidPct,
  isAsciiAlphanumeric,
  isAsciiHexDigit,
  isValidIpv4,
  isValidIpvFuture,
  isValidPort,
  isValidQueryOrFragment,
  isValidRegName,
  isValidScheme,
  isValidSegment,
  isValidSegmentNzNc,
  isValidUserinfo,
  schemePrefixLen,
  splitAuthorityFromPath,
  splitFragment,
  splitPathSegments,
  splitPort,
  splitQuery,
  splitUserinfo,
  startsWithAuthority,
} from "./domain/grammar.ts";
import { UriError } from "./error.ts";

/**
 * Parses `input` as a URI reference (absolute URI or relative reference,
 * RFC 3986 section 4.1) into the tree, validating every component.
 * Throws `UriError` on the first grammar violation.
 */
export function parse(input: string): UriReference {
  // 1. fragment: split at the first '#', validate pchar / "/" / "?"
  const [rest1, fragment] = splitFragment(input);
  if (fragment !== undefined) {
    checkPct("fragment", fragment);
    if (!isValidQueryOrFragment(fragment)) {
      throw new UriError("InvalidFragment", { value: fragment });
    }
  }
  // 2. query: split at the first '?', validate pchar / "/" / "?"
  const [rest, query] = splitQuery(rest1);
  if (query !== undefined) {
    checkPct("query", query);
    if (!isValidQueryOrFragment(query)) {
      throw new UriError("InvalidQuery", { value: query });
    }
  }
  // 3. scheme: `ALPHA *( ... ) ":"` at the start -> absolute URI, else relative-ref
  const prefixLen = schemePrefixLen(rest);
  if (prefixLen !== undefined) {
    const scheme = rest.slice(0, prefixLen - 1);
    if (!isValidScheme(scheme)) {
      throw new UriError("InvalidScheme", { value: scheme });
    }
    const afterScheme = rest.slice(prefixLen);
    const [authority, path] = parseHierPart(afterScheme);
    return { Absolute: { scheme, authority: authority ?? null, path, query: query ?? null, fragment: fragment ?? null } };
  }
  const [authority, path] = parseRelativePart(rest);
  return { Relative: { authority: authority ?? null, path, query: query ?? null, fragment: fragment ?? null } };
}

/** Renders a parsed tree back to its canonical string (section 5.3). */
export function render(reference: UriReference): string {
  return uriReferenceToUriString(reference);
}

/** hier-part = "//" authority path-abempty / path-absolute / path-rootless / path-empty. */
function parseHierPart(rest: string): [Authority | undefined, Path] {
  if (startsWithAuthority(rest)) {
    const afterSlashes = rest.slice(2);
    const [authorityStr, pathStr] = splitAuthorityFromPath(afterSlashes);
    const authority = parseAuthority(authorityStr);
    const path = parsePathAbempty(pathStr);
    return [authority, path];
  }
  return [undefined, parsePathNoAuthority(rest)];
}

/** relative-part = "//" authority path-abempty / path-absolute / path-noscheme / path-empty. */
function parseRelativePart(rest: string): [Authority | undefined, Path] {
  if (startsWithAuthority(rest)) {
    const afterSlashes = rest.slice(2);
    const [authorityStr, pathStr] = splitAuthorityFromPath(afterSlashes);
    const authority = parseAuthority(authorityStr);
    const path = parsePathAbempty(pathStr);
    return [authority, path];
  }
  if (rest.startsWith("/")) {
    return [undefined, parsePathAbsolute(rest)];
  }
  if (rest === "") {
    return [undefined, "Empty"];
  }
  // path-noscheme: the first segment must not contain ':'
  const segments = splitPathSegments(rest);
  if (segments.length > 0 && !isValidSegmentNzNc(segments[0]!)) {
    throw new UriError("InvalidPath", { value: rest });
  }
  return [undefined, parsePathSegments("path-noscheme", rest, "Noscheme")];
}

/**
 * path-abempty after an authority: starts with '/' or is empty; segments are
 * *pchar. An empty path normalizes to `"Empty"` (renders the same, keeps
 * build/parse trees equal).
 */
function parsePathAbempty(pathStr: string): Path {
  if (pathStr === "") {
    return "Empty";
  }
  // pathStr starts with '/': split gives a leading "" which is not a segment
  const raw = splitPathSegments(pathStr);
  const segments = raw.slice(1);
  for (const segment of segments) {
    checkPct("path", segment);
    if (!isValidSegment(segment)) {
      throw new UriError("InvalidPath", { value: pathStr });
    }
  }
  return { Abempty: [...segments] };
}

/** path-absolute (starts with '/') or path-rootless / path-empty for hier-part. */
function parsePathNoAuthority(rest: string): Path {
  if (rest === "") {
    return "Empty";
  }
  if (rest.startsWith("/")) {
    return parsePathAbsolute(rest);
  }
  return parsePathSegments("path-rootless", rest, "Rootless");
}

/** path-absolute = "/" [ segment-nz *( "/" segment ) ]. */
function parsePathAbsolute(pathStr: string): Path {
  const raw = splitPathSegments(pathStr);
  const segments = raw.slice(1); // drop the "" before the leading '/'
  for (const segment of segments) {
    checkPct("path", segment);
    if (!isValidSegment(segment)) {
      throw new UriError("InvalidPath", { value: pathStr });
    }
  }
  // "/" alone is valid (segment-nz is optional); "/…" needs a non-empty first segment
  if (segments.length > 1 && segments[0] === "") {
    throw new UriError("InvalidPath", { value: pathStr });
  }
  const owned = segments.length === 1 && segments[0] === "" ? [] : [...segments];
  return { Absolute: owned };
}

/** Splits `rest` into segments and validates each as *pchar, building the path form `tag`. */
function parsePathSegments(component: string, rest: string, tag: "Rootless" | "Noscheme"): Path {
  const segments = splitPathSegments(rest);
  for (const segment of segments) {
    checkPct(component, segment);
    if (!isValidSegment(segment)) {
      throw new UriError("InvalidPath", { value: rest });
    }
  }
  return { [tag]: [...segments] } as Path;
}

/** authority = [ userinfo "@" ] host [ ":" port ]. */
function parseAuthority(input: string): Authority {
  if (!hasOnlyValidPct(input)) {
    throw new UriError("InvalidPctEncoded", { component: "authority", value: input });
  }
  const [userinfo, hostPort] = splitUserinfo(input);
  if (userinfo !== undefined && !isValidUserinfo(userinfo)) {
    throw new UriError("InvalidUserinfo", { value: userinfo });
  }
  // IP-literal hosts carry their port after the closing bracket
  const bracketEnd = hostPort.indexOf("]");
  if (bracketEnd >= 0) {
    if (!hostPort.startsWith("[")) {
      throw new UriError("InvalidAuthority", { value: input });
    }
    const literal = hostPort.slice(1, bracketEnd);
    const after = hostPort.slice(bracketEnd + 1);
    let port: string | undefined;
    if (after.startsWith(":")) {
      port = after.slice(1);
    } else if (after !== "") {
      throw new UriError("InvalidAuthority", { value: input });
    }
    if (port !== undefined && !isValidPort(port)) {
      throw new UriError("InvalidPort", { value: port });
    }
    const host = parseIpLiteral(literal);
    return { userinfo: userinfo ?? null, host, port: port ?? null };
  }
  if (hostPort.includes("[") || hostPort.includes("]")) {
    throw new UriError("InvalidAuthority", { value: input });
  }
  const [hostStr, port] = splitPort(hostPort);
  if (port !== undefined && !isValidPort(port)) {
    throw new UriError("InvalidPort", { value: port });
  }
  const host = parseHost(hostStr);
  return { userinfo: userinfo ?? null, host, port: port ?? null };
}

/** host = IP-literal / IPv4address / reg-name. */
function parseHost(input: string): Host {
  if (isValidIpv4(input)) {
    return { Ipv4: Ipv4Address.parse(input)! }; // ipv4 checked
  }
  if (!isValidRegName(input)) {
    // digits-and-dots but not a valid dec-octet quad -> still a reg-name
    // unless it contains other invalid chars; reg-name allows digits/dots
    if ([...input].every((c) => isAsciiAlphanumeric(c) || c === "." || c === "-")) {
      return { RegName: input };
    }
    throw new UriError("InvalidHost", { value: input });
  }
  return { RegName: input };
}

/** The bracketed IP-literal content: IPv6address (with optional zone) or IPvFuture. */
function parseIpLiteral(input: string): Host {
  const ipv6 = Ipv6Address.parse(input);
  if (ipv6 !== undefined) {
    return { IpLiteral: { Ipv6: ipv6 } };
  }
  if (isValidIpvFuture(input)) {
    return { IpLiteral: { IpvFuture: input } };
  }
  if ([...input].every((c) => isAsciiHexDigit(c) || c === ":" || c === ".")) {
    throw new UriError("InvalidIpv6Address", { value: input });
  }
  throw new UriError("InvalidIpLiteral", { value: input });
}

/** Every "%" must start a valid "%HH" triple; otherwise the component is rejected. */
function checkPct(component: string, value: string): void {
  if (!hasOnlyValidPct(value)) {
    throw new UriError("InvalidPctEncoded", { component, value });
  }
}

/**
 * Percent-decodes a component value into raw bytes (`%HH` -> byte; other chars
 * passed through as their UTF-8 bytes). Rust `Vec<u8>` -> `Uint8Array`.
 * Throws `UriError` on a bad pct-encoded triple.
 */
export function percentDecode(value: string): Uint8Array {
  checkPct("percent-decode input", value);
  const bytes = new TextEncoder().encode(value);
  const out: number[] = [];
  let i = 0;
  while (i < bytes.length) {
    if (bytes[i] === 0x25) {
      // '%' — the two following bytes are HEXDIG (checked above)
      const hex = String.fromCharCode(bytes[i + 1]!, bytes[i + 2]!);
      out.push(Number.parseInt(hex, 16));
      i += 3;
    } else {
      out.push(bytes[i]!);
      i += 1;
    }
  }
  return Uint8Array.from(out);
}

/** Percent-decodes into a String (UTF-8 lossy). */
export function percentDecodeStr(value: string): string {
  // TextDecoder defaults to non-fatal (lossy) decoding, like Rust's from_utf8_lossy
  return new TextDecoder().decode(percentDecode(value));
}

/**
 * Splits an absolute URI's query into `k=v` pairs (section 3.4 convention:
 * split on "&", then on the first "="), percent-decoding keys and values.
 * Returns `undefined` when the URI has no query (Rust `None`).
 */
export function queryPairs(uri: Uri): [string, string][] | undefined {
  const query = uri.query;
  if (query === null || query === undefined) {
    return undefined;
  }
  const pairs: [string, string][] = [];
  for (const pair of query.split("&")) {
    if (pair === "") {
      continue;
    }
    const eq = pair.indexOf("=");
    const key = eq < 0 ? pair : pair.slice(0, eq);
    const value = eq < 0 ? "" : pair.slice(eq + 1);
    pairs.push([percentDecodeStr(key), percentDecodeStr(value)]);
  }
  return pairs;
}
