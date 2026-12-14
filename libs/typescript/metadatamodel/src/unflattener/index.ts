// `unflattener` subdomain: convert a 2D table (`rows::RowTable`) back into a
// deeply nested collection written to a destination, grouping rows into
// instances by signature (primary-key columns) and respecting field
// cardinality on write. Port of
// libs/rust/metadatamodel/src/unflattener/{mod,domain,application}.rs.

export * from "./domain.ts";
export * from "./application.ts";
