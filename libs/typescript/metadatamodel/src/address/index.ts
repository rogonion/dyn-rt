// `address` subdomain: node ids (`<depth>.<key>`, e.g. `2.Bio`) as the short
// unique identification of a field/group — the mandatory `group:depth`
// combined with the key unique within the parent — plus find/walk use cases
// (find by id, linear dive, parent/children/next/prev cursor moves) for
// walking a metadata model tree relative to a cursor position.
// Port of libs/rust/metadatamodel/src/address/{mod,domain,application}.rs.

export * from "./domain.ts";
export * from "./application.ts";
