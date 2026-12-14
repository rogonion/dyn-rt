//! The RFC 3986 (STD 66) URI tree and grammar (ADR 0005), ported from
//! libs/rust/uri/src/domain/mod.rs: `grammar` (char-class validators +
//! splitters), `ip` (IP-literal / IPv4 / IPv6), `authority`, `path`,
//! `reference` (Uri / RelativeRef / UriReference), `builder` (UriBuilder).

export * from "./authority.ts";
export * from "./builder.ts";
export * from "./grammar.ts";
export * from "./ip.ts";
export * from "./path.ts";
export * from "./reference.ts";
