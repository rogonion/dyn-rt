//! Domain layer, split by ROLE mirroring jupyter-notebook-runtime (ADR 0018):
//! `reference` (shared vocabulary + error), `client` (the `ReferenceExecutor`
//! port — the consumer side that sends frames), `server` (the
//! `PathNotebookRegistry` port — the provider/hub side holding the registry),
//! `kernel` (the reference → frame mapping the kernel answers). No
//! `extensions` folder: vendor protocol extensions live in the jupyter crate.
//! All re-exported flat.

pub mod client;
pub mod kernel;
pub mod reference;
pub mod server;

pub use client::*;
pub use kernel::*;
pub use reference::*;
pub use server::*;
