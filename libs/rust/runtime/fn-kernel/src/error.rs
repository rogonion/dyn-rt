//! One closed error enum for the fn-kernel module (ADR 0002).

use std::fmt;

/// Errors raised by the fn-kernel module.
#[derive(Debug)]
#[non_exhaustive]
pub enum FnKernelError {
    /// The code-cell markdown failed to parse.
    Markdown { message: String },
    /// The invoke directive's payload could not be parsed as its declared
    /// format, or lacks `fn_name` / a well-shaped `arguments` table. Also:
    /// no directive addressed to this kernel in the cell, or an unknown op
    /// path under `dynrt://fn-kernel/`.
    InvokeParse { message: String },
    /// No function is registered under this name.
    UnknownFn { name: String },
    /// An argument could not be resolved (unknown type, missing field, bad
    /// nested invocation).
    ArgError { message: String },
    /// A ctx directive failed (missing key/value, key not present, …).
    CtxError { message: String },
    /// A directive body failed to (de)serialize as its declared format
    /// (typed directive builders in `adapters/directives.rs`).
    Payload { message: String },
    /// A registered function returned an error.
    FnFailed { name: String, message: String },
    /// An underlying adapter failed.
    Adapter(Box<dyn std::error::Error>),
}

impl fmt::Display for FnKernelError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            FnKernelError::Markdown { message } => write!(f, "markdown error: {message}"),
            FnKernelError::InvokeParse { message } => write!(f, "invoke parse error: {message}"),
            FnKernelError::UnknownFn { name } => write!(f, "unknown fn: {name}"),
            FnKernelError::ArgError { message } => write!(f, "argument error: {message}"),
            FnKernelError::CtxError { message } => write!(f, "ctx error: {message}"),
            FnKernelError::Payload { message } => write!(f, "directive payload error: {message}"),
            FnKernelError::FnFailed { name, message } => write!(f, "fn '{name}' failed: {message}"),
            FnKernelError::Adapter(err) => write!(f, "fn-kernel adapter failed: {err}"),
        }
    }
}

impl std::error::Error for FnKernelError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            FnKernelError::Adapter(err) => Some(err.as_ref()),
            _ => None,
        }
    }
}

impl From<dyn_rt_md_directive::MdDirectiveError> for FnKernelError {
    fn from(err: dyn_rt_md_directive::MdDirectiveError) -> Self {
        FnKernelError::Markdown {
            message: err.to_string(),
        }
    }
}
