// `flattener` subdomain: convert nested objects/collections into a
// `rows::RowTable` — a row-map table keyed by `address::RowKey` columns —
// plus optionally writing the table to a destination 2D collection.
// Port of libs/rust/metadatamodel/src/flattener/{mod,domain,application}.rs.

export * from "./domain.ts";
export * from "./application.ts";
