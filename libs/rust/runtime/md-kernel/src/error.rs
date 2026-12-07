//! One closed error enum for the md-kernel module (ADR 0002).

use std::fmt;

/// Errors raised by the md-kernel module.
#[derive(Debug)]
#[non_exhaustive]
pub enum MdKernelError {
    /// The code-cell markdown failed to parse/render.
    Markdown { message: String },
    /// A directive was malformed (e.g. an empty key).
    Directive { message: String },
    /// The kernel-configuration snippet could not be parsed as its declared
    /// format (toml/json/yaml).
    ConfigParse { format: String, message: String },
    /// No kernelspec matches the cell's kernel request and no default kernel
    /// is configured.
    NoMatchingKernel { message: String },
    /// The kernel request names the md-kernel's own spec — routing there
    /// would recurse.
    SelfRoute { name: String },
    /// The incoming message already carries a proxy stamp — it was routed by
    /// an md-kernel instance already (possibly another one in a distributed
    /// setup); proxying again would loop.
    AlreadyProxied { by: String },
    /// An underlying adapter failed.
    Adapter(Box<dyn std::error::Error>),
}

impl fmt::Display for MdKernelError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            MdKernelError::Markdown { message } => write!(f, "markdown error: {message}"),
            MdKernelError::Directive { message } => write!(f, "directive error: {message}"),
            MdKernelError::ConfigParse { format, message } => {
                write!(f, "kernel config parse error ({format}): {message}")
            }
            MdKernelError::NoMatchingKernel { message } => {
                write!(f, "no kernelspec matches the kernel request: {message}")
            }
            MdKernelError::SelfRoute { name } => {
                write!(f, "md-kernel cannot route to its own spec: {name}")
            }
            MdKernelError::AlreadyProxied { by } => {
                write!(
                    f,
                    "message was already proxied by md-kernel instance {by}; refusing to proxy again"
                )
            }
            MdKernelError::Adapter(err) => write!(f, "md-kernel adapter failed: {err}"),
        }
    }
}

impl std::error::Error for MdKernelError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            MdKernelError::Adapter(err) => Some(err.as_ref()),
            _ => None,
        }
    }
}

impl From<dyn_rt_comrak_markdown::MarkdownError> for MdKernelError {
    fn from(err: dyn_rt_comrak_markdown::MarkdownError) -> Self {
        MdKernelError::Markdown {
            message: err.to_string(),
        }
    }
}
