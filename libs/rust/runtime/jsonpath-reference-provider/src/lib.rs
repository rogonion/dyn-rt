//! dyn-rt jsonpath reference provider (ADR 0018/0019): the db_type `jsonpath`
//! [`ReferenceProvider`] for the
//! [reference-router-kernel](../reference-router-kernel). The router hands
//! `find` the ENTIRE RAW cell markdown (exactly like the md-router-kernel
//! hands raw code to downstream kernels); this provider recognizes its OWN
//! tag in that code and parses its own grammar:
//!
//! ```toml
//! # dynrt.jsonpath-reference-provider.lookup — the provider's own tag
//! key = "$.refs.add"
//! ```
//!
//! The provider is a `JsonPathRegistry<Reference>`: register a pattern ->
//! reference, and `find` matches the lookup `key` against the registered
//! patterns via the lineage index. The pattern grammar belongs to
//! `dyn-rt-jsonpath`; the router never sees any of this.
//!
//! This crate is a pure adapter: the port ([`ReferenceProvider`]) and the
//! [`Reference`] type live in the reference-router-kernel domain, so a bespoke
//! reference db (kafka events, a SQL table, …) is another adapter crate
//! implementing the same port under its own db_type — the router does not
//! change.

pub mod adapters;

pub use adapters::jsonpath_provider::*;
