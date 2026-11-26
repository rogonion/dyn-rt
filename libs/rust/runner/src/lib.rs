//! dyn-rt runner module (ADR 0011): an execution substrate over the
//! dynamic layer. The `Runner` (application) is a dumb middleman over two
//! domain ports — `Locator` and `Kernel` — walking `locate → dispatch on the
//! cell's execution kind → call the matching model method` (`script` /
//! `callable`) over open reflected entity maps, with post-processing passed
//! explicitly as `hooks` (begin/output/end). Core is standalone: no
//! schema/manipulation imports, no executor, no serde in
//! domain/application (wire JSON is an adapter concern).

pub mod adapters;
pub mod application;
pub mod domain;

pub use application::Runner;
pub use domain::*;
