// dyn-rt metadatamodel module — the metadata model on top of the shape layer
// (ADR 0007): one submodule per subdomain under src/, each with domain.ts /
// application.ts, re-exported here as namespaces. The model is a plain-object
// tree (TS EntityMap), not a concrete struct; field/group property keys are
// namespaced `<section>:<key>`. Schema-free on this branch: no conversion or
// validation of data here — that lives in the runtime kernel stack.
// Port of libs/rust/metadatamodel.

export * from "./error.ts";
export * as address from "./address/index.ts";
export * as core from "./core/index.ts";
export * as database from "./database/index.ts";
export * as fieldcolumns from "./fieldcolumns/index.ts";
export * as filter from "./filter/index.ts";
export * as flattener from "./flattener/index.ts";
export * as groupindex from "./groupindex/index.ts";
export * as iter from "./iter/index.ts";
export * as rows from "./rows/index.ts";
export * as unflattener from "./unflattener/index.ts";
