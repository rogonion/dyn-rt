// `rows` subdomain: the row-map table (`RowTable`) — a 2D table whose rows
// are key→cell maps (column key = the flattened `address::RowKey`), with the
// column read order held separately and stack/queue-style single-row
// management (push front/back/at index, pop front/back/at index, flush) —
// plus conversions from/to the positional 2D form and streaming
// writer/reader. Port of libs/rust/metadatamodel/src/rows/{mod,domain,application}.rs.

export * from "./domain.ts";
export * from "./application.ts";
