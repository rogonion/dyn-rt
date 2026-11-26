//! dyn-rt runner module (ADR 0011, proposed): an execution substrate over the
//! dynamic layer. The `Runner` (application, next) composes the domain ports
//! — `Locator`, `KernelFinder`, `Kernel` (streaming), `PostHandler` — over
//! open reflected entity maps. Core is standalone: no schema/manipulation
//! imports, no executor, no serde in domain/application (wire JSON is
//! `shared::Value` in adapters).

pub mod domain;

pub use domain::*;
