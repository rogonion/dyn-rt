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
    /// No handler is registered for the `dynrt:kernel` directive value and no
    /// default handler exists.
    NoHandler { kernel: String },
    /// A directive handler failed while processing a cell.
    Handler { message: String },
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
            MdKernelError::NoHandler { kernel } => {
                write!(f, "no directive handler registered for kernel: {kernel}")
            }
            MdKernelError::Handler { message } => write!(f, "handler error: {message}"),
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
