// `groupindex` application layer. The Rust subdomain
// (libs/rust/metadatamodel/src/groupindex/) has no application module — it
// is pure data structures over rows plus the signature renderer (domain.ts),
// with no dependency on the metadata model itself — so this file exists only
// for structural parity with the other subdomains and intentionally exports
// nothing.

export {};
