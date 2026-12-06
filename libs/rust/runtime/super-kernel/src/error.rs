//! One closed error enum for the super-kernel module (ADR 0002).

use std::fmt;

/// Errors raised by the super-kernel module.
#[derive(Debug)]
#[non_exhaustive]
pub enum SuperKernelError {
    /// The code-cell markdown failed to parse/render.
    Markdown { message: String },
    /// A directive was malformed (e.g. an empty key).
    Directive { message: String },
    /// No handler is registered for the `dynrt:kernel` directive value and no
    /// default handler exists.
    NoHandler { kernel: String },
    /// A directive handler failed while processing a cell.
    Handler { message: String },
    /// An underlying adapter failed.
    Adapter(Box<dyn std::error::Error>),
}

impl fmt::Display for SuperKernelError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SuperKernelError::Markdown { message } => write!(f, "markdown error: {message}"),
            SuperKernelError::Directive { message } => write!(f, "directive error: {message}"),
            SuperKernelError::NoHandler { kernel } => {
                write!(f, "no directive handler registered for kernel: {kernel}")
            }
            SuperKernelError::Handler { message } => write!(f, "handler error: {message}"),
            SuperKernelError::Adapter(err) => write!(f, "super-kernel adapter failed: {err}"),
        }
    }
}

impl std::error::Error for SuperKernelError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            SuperKernelError::Adapter(err) => Some(err.as_ref()),
            _ => None,
        }
    }
}

impl From<dyn_rt_comrak_markdown::MarkdownError> for SuperKernelError {
    fn from(err: dyn_rt_comrak_markdown::MarkdownError) -> Self {
        SuperKernelError::Markdown {
            message: err.to_string(),
        }
    }
}
