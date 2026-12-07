//! reference-router-kernel application, kernel subdomain (ADR 0018/0019):
//! the `ReferenceRegistry` (db_type -> provider), lookup parsing (router-level
//! fields only — providers parse their own tags from the raw code), and the
//! `ReferenceRouterKernel` backend.

pub mod invoke;
pub mod reference_router_kernel;
pub mod registry;

pub use invoke::*;
pub use reference_router_kernel::*;
pub use registry::*;
