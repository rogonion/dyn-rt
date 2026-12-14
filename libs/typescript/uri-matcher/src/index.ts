// dyn-rt uri-matcher module (ADR 0002/0007), port of libs/rust/uri-matcher: a
// general-purpose URI pattern matching engine (zenoh-style key expressions
// over RFC 3986 URIs, extended with `{a,b}` XOR alternation) — patterns like
// `mailto:*@gmail.com`, `dynrt://**`, `dynrt://h/{config,invoke}` with `*` (one
// segment / substring), `**` (any depth), and exact ?query/#frag when present.
// Flat layout mirrors the Rust crate: `domain` (the UriPattern tree + chunk
// parsing/compilation + the canonical toPatternString() re-render),
// `application` (parsePattern / matches / matchesStr against a parsed
// @dyn-rt/uri Uri), `error` (the one UriPatternError class). There is no
// adapters/serde_json port: JSON is native in TS.

export * from "./domain.ts";
export * from "./application.ts";
export * from "./error.ts";
