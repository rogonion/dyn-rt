// `filter` subdomain: filter source data (whose structure is defined by a
// metadata model) through query conditions — logical operators and
// per-field conditions, returning the indexes that did not pass.
// Port of libs/rust/metadatamodel/src/filter/{mod,domain,application,conditions}.rs.

export * from "./domain.ts";
export * from "./conditions.ts";
export * from "./application.ts";
