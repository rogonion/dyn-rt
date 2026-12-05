//! dyn-rt metadatamodel module — the metadata model on top of the json
//! modules (ADR 0007: one submodule per subdomain under `src/`, each with
//! its own domain/application/adapters).
//!
//! Subdomains (port order): `core`, `fieldcolumns`, `database`, `filter`,
//! `iter`, `flattener`, `unflattener`, plus the reusable `groupindex`
//! (instance/signature machinery extracted from `unflattener`), the
//! `address` node-id/walk module, and `rows` (the row-map table the
//! flattener/unflattener pivot onto).
//!
//! The metadata model is an `EntityMap` tree, not a concrete struct
//! (extensibility; props may hold any reflected value, e.g. hook references
//! with real functions), and field/group property keys are namespaced
//! `<section>:<key>`.

pub mod address;
pub mod core;
pub mod database;
pub mod error;
pub mod fieldcolumns;
pub mod filter;
pub mod flattener;
pub mod groupindex;
pub mod iter;
pub mod rows;
pub mod unflattener;

pub use error::MetadatamodelError;
