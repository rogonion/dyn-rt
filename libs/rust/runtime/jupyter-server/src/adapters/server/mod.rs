//! jupyter-server adapters, server subdomain (ADR 0019/0024): the DEFAULT
//! adapters. Contents store, kernel manager (registry + provisioner + channel
//! listeners), session manager, and the busy→outputs→idle→reply dispatch live
//! here, plus the composed `DefaultJupyterServer` in `inprocess.rs`.

pub mod contents;
pub mod dispatch;
pub mod inprocess;
pub mod kernel_manager;
pub mod sessions;

pub use contents::*;
pub use dispatch::*;
pub use inprocess::*;
pub use kernel_manager::*;
pub use sessions::*;
