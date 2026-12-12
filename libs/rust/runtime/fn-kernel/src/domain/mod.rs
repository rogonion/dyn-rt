//! fn-kernel domain, split by subdomain (ADR 0018/0019/0024):
//! `kernel.rs` (op URI constants, `InvokeSpec`, the `FnRegistry` role port and
//! the composite `FnKernel` port), `ctx.rs` (`FnContext`), `invoke.rs` (the
//! `dynrt://fn-kernel/*` directive grammar + iopub message builders).

pub mod ctx;
pub mod invoke;
pub mod kernel;

pub use ctx::*;
pub use invoke::*;
pub use kernel::*;
