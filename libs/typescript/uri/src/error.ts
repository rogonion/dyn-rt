//! One closed error class for the uri module (ADR 0002), port of
//! libs/rust/uri/src/error.rs. Rust `enum UriError` -> a single `UriError`
//! class with a `kind` discriminant (the variant name) plus the variant's
//! fields (`value`, `component`); the `Display` impl becomes the `message`
//! computed in the constructor. Rust `Result<T, UriError>` -> throw / catch
//! `UriError`.

/** The closed set of error kinds (the Rust enum variants, `#[non_exhaustive]`). */
export type UriErrorKind =
  | "InvalidScheme"
  | "InvalidFragment"
  | "InvalidQuery"
  | "InvalidAuthority"
  | "InvalidUserinfo"
  | "InvalidHost"
  | "InvalidIpv4Address"
  | "InvalidIpLiteral"
  | "InvalidIpv6Address"
  | "InvalidIpFuture"
  | "InvalidPort"
  | "InvalidPath"
  | "InvalidPctEncoded"
  | "Adapter";

/**
 * Formats a string like Rust's `{:?}` debug formatting (used by the Rust
 * `Display` impl for the `value` fields): wrap in double quotes, escape
 * `"`, `\`, and the common control chars, and render other non-printable
 * chars as `\u{..}`.
 */
export function debugStr(value: string): string {
  let out = '"';
  for (const c of value) {
    switch (c) {
      case '"':
        out += '\\"';
        break;
      case "\\":
        out += "\\\\";
        break;
      case "\n":
        out += "\\n";
        break;
      case "\r":
        out += "\\r";
        break;
      case "\t":
        out += "\\t";
        break;
      default: {
        const code = c.codePointAt(0) ?? 0;
        if (code < 0x20 || code === 0x7f) {
          out += `\\u{${code.toString(16)}}`;
        } else {
          out += c;
        }
      }
    }
  }
  return out + '"';
}

/** The fields carried by the variants that have them. */
export interface UriErrorFields {
  /** The offending component value (`value` in Rust). */
  value?: string;
  /** The component name (only `InvalidPctEncoded`'s `component`). */
  component?: string;
  /** Free-form detail (only `Adapter`, replacing the boxed source error). */
  detail?: string;
}

/** Builds the `Display` message for a variant + fields (port of `fmt::Display`). */
function messageFor(kind: UriErrorKind, fields: UriErrorFields): string {
  const value = fields.value ?? "";
  switch (kind) {
    case "InvalidScheme":
      return `invalid scheme: ${debugStr(value)}`;
    case "InvalidFragment":
      return `invalid fragment: ${debugStr(value)}`;
    case "InvalidQuery":
      return `invalid query: ${debugStr(value)}`;
    case "InvalidAuthority":
      return `invalid authority: ${debugStr(value)}`;
    case "InvalidUserinfo":
      return `invalid userinfo: ${debugStr(value)}`;
    case "InvalidHost":
      return `invalid host: ${debugStr(value)}`;
    case "InvalidIpv4Address":
      return `invalid IPv4 address (dec-octet out of range): ${debugStr(value)}`;
    case "InvalidIpLiteral":
      return `invalid IP-literal: ${debugStr(value)}`;
    case "InvalidIpv6Address":
      return `invalid IPv6 address: ${debugStr(value)}`;
    case "InvalidIpFuture":
      return `invalid IPvFuture: ${debugStr(value)}`;
    case "InvalidPort":
      return `invalid port (not *DIGIT): ${debugStr(value)}`;
    case "InvalidPath":
      return `invalid path: ${debugStr(value)}`;
    case "InvalidPctEncoded":
      return `invalid pct-encoded in ${fields.component ?? ""}: ${debugStr(value)}`;
    case "Adapter":
      return `uri adapter failed: ${fields.detail ?? ""}`;
  }
}

/**
 * The one error type thrown while parsing or rendering a URI reference
 * (RFC 3986). `kind` is the Rust variant name; `message` matches the Rust
 * `Display` output, so the shared conformance table's `error` fragments
 * match exactly.
 */
export class UriError extends Error {
  readonly kind: UriErrorKind;
  readonly value: string | undefined;
  readonly component: string | undefined;

  constructor(kind: UriErrorKind, fields: UriErrorFields = {}) {
    super(messageFor(kind, fields));
    this.name = "UriError";
    this.kind = kind;
    this.value = fields.value;
    this.component = fields.component;
    // `Adapter` carries the underlying cause, like Rust's `Error::source()`.
    if (kind === "Adapter" && fields.detail !== undefined) {
      (this as { cause?: unknown }).cause = fields.detail;
    }
  }
}
