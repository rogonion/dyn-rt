// dyn-rt uri module — one package, hexagon inside (ADR 0007): domain (the
// RFC 3986 UriReference tree + grammar validators + IP literals + the
// validating UriBuilder, std only), application (parse / render /
// percent_decode / query_pairs). Port of libs/rust/uri. Section 5 reference
// resolution (merging against a base) is deliberately out of scope.
// There is no adapters/serde_json port: JSON is native in TS, and the parsed
// tree JSON-matches the shared conformance table libs/testdata/uri/cases.json
// via plain JSON.stringify.

export * as domain from "./domain/index.ts";
export * from "./domain/index.ts";
export * from "./application.ts";
export * from "./error.ts";
