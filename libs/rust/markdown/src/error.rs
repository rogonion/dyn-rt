//! One closed error enum for the markdown module (ADR 0002).

use std::fmt;

/// Errors raised by the markdown module.
#[derive(Debug)]
#[non_exhaustive]
pub enum MarkdownError {
    /// Parsing the markdown text failed.
    Parse { message: String },
    /// Rendering an AST back to markdown failed.
    Render { message: String },
    /// An underlying adapter failed.
    Adapter(Box<dyn std::error::Error>),
}

impl fmt::Display for MarkdownError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            MarkdownError::Parse { message } => write!(f, "markdown parse failed: {message}"),
            MarkdownError::Render { message } => write!(f, "markdown render failed: {message}"),
            MarkdownError::Adapter(err) => write!(f, "markdown adapter failed: {err}"),
        }
    }
}

impl std::error::Error for MarkdownError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            MarkdownError::Adapter(err) => Some(err.as_ref()),
            _ => None,
        }
    }
}

impl Clone for MarkdownError {
    fn clone(&self) -> Self {
        match self {
            MarkdownError::Parse { message } => MarkdownError::Parse {
                message: message.clone(),
            },
            MarkdownError::Render { message } => MarkdownError::Render {
                message: message.clone(),
            },
            // boxed errors are not cloneable; re-wrap the display text
            MarkdownError::Adapter(err) => MarkdownError::Adapter(err.to_string().into()),
        }
    }
}
