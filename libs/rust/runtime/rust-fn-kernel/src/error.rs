//! One closed error enum for the rust-fn-kernel module (ADR 0002).

use std::fmt;

/// Errors raised by the rust-fn-kernel module.
#[derive(Debug)]
#[non_exhaustive]
pub enum RustFnError {
    /// The code-cell markdown failed to parse.
    Markdown { message: String },
    /// The `dynrt.rust-fn-kernel.invoke` snippet could not be parsed as its
    /// declared format or lacks `fn_name` / well-shaped `arguments`.
    InvokeParse { message: String },
    /// No function is registered under this name.
    UnknownFn { name: String },
    /// An argument could not be resolved (unknown type, missing field, bad
    /// nested invocation).
    ArgError { message: String },
    /// A registered function returned an error.
    FnFailed { name: String, message: String },
    /// An underlying adapter failed.
    Adapter(Box<dyn std::error::Error>),
}

impl fmt::Display for RustFnError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            RustFnError::Markdown { message } => write!(f, "markdown error: {message}"),
            RustFnError::InvokeParse { message } => write!(f, "invoke parse error: {message}"),
            RustFnError::UnknownFn { name } => write!(f, "unknown fn: {name}"),
            RustFnError::ArgError { message } => write!(f, "argument error: {message}"),
            RustFnError::FnFailed { name, message } => {
                write!(f, "fn '{name}' failed: {message}")
            }
            RustFnError::Adapter(err) => write!(f, "rust-fn-kernel adapter failed: {err}"),
        }
    }
}

impl std::error::Error for RustFnError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            RustFnError::Adapter(err) => Some(err.as_ref()),
            _ => None,
        }
    }
}
