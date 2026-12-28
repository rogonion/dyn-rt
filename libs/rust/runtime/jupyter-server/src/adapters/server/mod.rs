//! jupyter-server adapters, server subdomain (ADR 0019/0024): the DEFAULT
//! adapters. Contents store, kernel manager (registry + provisioner + channel
//! listeners), session manager, and the busy→outputs→idle→reply dispatch live
//! here, plus the composed `DefaultJupyterServer` in `default_server.rs`.

pub mod contents;
pub mod default_server;
pub mod dispatch;
pub mod kernel_manager;
pub mod sessions;

pub use contents::*;
pub use default_server::*;
pub use dispatch::*;
pub use kernel_manager::*;
pub use sessions::*;
