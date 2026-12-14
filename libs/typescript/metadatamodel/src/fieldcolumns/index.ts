// `fieldcolumns` subdomain: the metadata model's fields as columns of a flat
// table, keyed by `address::RowKey` with the read order in a separate array
// (port of go-metadatamodel/fieldcolumns, redone around RowKeys).
// Port of libs/rust/metadatamodel/src/fieldcolumns/{mod,domain,application}.rs.

export * from "./domain.ts";
export * from "./application.ts";
