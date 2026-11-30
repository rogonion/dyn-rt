//! Adapters for the jupyter-notebook-runtime module (ADR 0017). Per the module
//! scope, NO server adapters ship here: the ports are transport-agnostic and
//! users build their own in-memory or server (WebSocket/REST/ZMQ) adapters —
//! the TypeScript spec's shapes carry no server-specific sauce. The one adapter
//! shipped is the current in-program setup: `fn_backend` (feature `fn`), which
//! bridges a notebook-runtime `KernelDispatcher` (e.g. `FnKernel`) into a
//! `KernelBackend` so dyn-rt hooks/fn references execute through the Jupyter
//! protocol layer.

#[cfg(feature = "fn")]
pub mod fn_backend;
