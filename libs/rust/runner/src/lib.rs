//! dyn-rt runner module (ADR 0011): an execution substrate over the
//! dynamic layer. The `Runner` (application) is a dumb middleman composing
//! the three domain ports — `Locator`, `Kernel` (streaming; its own
//! registry), `PostHandler` — over open reflected entity maps, walking
//! `locate → execute → posthandle` and returning plain `Ok`/`Err`.
//! Core is standalone: no schema/manipulation imports, no executor, no
//! serde in domain/application (wire JSON is an adapter concern).

pub mod adapters;
pub mod application;
pub mod domain;

pub use application::Runner;
pub use domain::*;
