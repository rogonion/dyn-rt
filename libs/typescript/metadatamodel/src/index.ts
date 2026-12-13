// dyn-rt metadatamodel module — the metadata model on top of the shape layer
// (ADR 0007): one submodule per subdomain under src/, each with domain.ts /
// application.ts. The model is a plain-object tree (TS EntityMap), not a
// concrete struct; field/group property keys are namespaced `<section>:<key>`.
// Port of libs/rust/metadatamodel.

export * from "./error.ts";
