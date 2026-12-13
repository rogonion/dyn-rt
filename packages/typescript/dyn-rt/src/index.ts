// Publishable facade for the dyn-rt TypeScript modules (ADR 0003): one
// package, subpath exports per module so consumers only bundle what they
// use. Mirrors packages/rust/dyn-rt.
//
// Branch note (jupyter-server re-port): libs/typescript is being re-ported
// from the Rust branch module by module; subpath exports are re-added as
// each module lands.
