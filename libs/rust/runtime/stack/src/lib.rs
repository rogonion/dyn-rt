//! dyn-rt-stack — the composition root of the dyn-rt runtime (ADR 0024).
//!
//! Every runtime piece (jupyter-server, jupyter-client, md-uri-router-kernel,
//! fn-kernel, key-router-kernel, manipulation-kernel) is a single composite port
//! or registry of fns with a `Default*` adapter, so a program that needs the
//! whole runtime does not wire servers/clients/kernels by hand: it
//! takes a [`Stack`] and overrides any piece at initialization.
//!
//! - [`domain::Stack`] — the composed runtime: one `Arc<dyn Server>`,
//!   one `Arc<dyn Client>`, plus handles to the router provisioner and the fn /
//!   key-router registries (register functions and lookups through them).
//! - [`application::StackBuilder`] / [`application::compose_default_stack`]
//!   — the default wiring (in-process server; `dynrt` router with `fn` and
//!   `key-router` registered; in-process client) and the override seams:
//!   `with_provisioner` (take over the kernel set), `with_server`,
//!   `with_client`, `with_fn_registry`, `with_key_registry`. The stack
//!   implements no port itself, so this composition lives in `application.rs`,
//!   not `adapters/` (ADR 0024).
//!
//! ```rust
//! use dyn_rt_stack::compose_default_stack;
//!
//! # #[tokio::main]
//! # async fn main() {
//! let stack = compose_default_stack();
//! let specs: Vec<String> = stack
//!     .client()
//!     .list_kernel_specs()
//!     .await
//!     .unwrap()
//!     .iter()
//!     .map(|s| s.name.clone())
//!     .collect();
//! assert!(specs.contains(&"dynrt".to_string()));
//! assert!(specs.contains(&"fn".to_string()));
//! assert!(specs.contains(&"key-router".to_string()));
//! # }
//! ```

pub mod application;
pub mod domain;

pub use application::{StackBuilder, compose_default_stack};
pub use domain::Stack;
