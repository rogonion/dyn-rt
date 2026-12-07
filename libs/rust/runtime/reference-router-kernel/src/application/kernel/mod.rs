//! reference-router-kernel application, kernel subdomain (ADR 0018/0019):
//! the `ReferenceRegistry` (db_type -> provider), lookup parsing, the jsonpath
//! provider, and the `ReferenceRouterKernel` backend.

pub mod invoke;
pub mod jsonpath_provider;
pub mod reference_router_kernel;
pub mod registry;

pub use invoke::*;
pub use jsonpath_provider::*;
pub use reference_router_kernel::*;
pub use registry::*;
