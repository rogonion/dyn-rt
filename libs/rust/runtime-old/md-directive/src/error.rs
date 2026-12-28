//! One closed error enum for the md-directive module (ADR 0002).

use std::fmt;

/// Errors raised by the md-directive module.
#[derive(Debug)]
#[non_exhaustive]
pub enum MdDirectiveError {
    /// The code-cell markdown failed to parse.
    Markdown { message: String },
    /// A payload operation was attempted on a pure-URI directive (no body).
    NoBody { uri: String },
    /// A body could not be parsed as its declared format into the typed shape.
    PayloadParse { format: String, message: String },
    /// A typed shape could not be serialized as the declared format.
    PayloadSerialize { format: String, message: String },
    /// An underlying adapter failed.
    Adapter(Box<dyn std::error::Error>),
}

impl fmt::Display for MdDirectiveError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            MdDirectiveError::Markdown { message } => write!(f, "markdown error: {message}"),
            MdDirectiveError::NoBody { uri } => {
                write!(f, "pure-URI directive {uri} has no body to read")
            }
            MdDirectiveError::PayloadParse { format, message } => {
                write!(f, "payload parse error ({format}): {message}")
            }
            MdDirectiveError::PayloadSerialize { format, message } => {
                write!(f, "payload serialize error ({format}): {message}")
            }
            MdDirectiveError::Adapter(err) => write!(f, "md-directive adapter failed: {err}"),
        }
    }
}

impl std::error::Error for MdDirectiveError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            MdDirectiveError::Adapter(err) => Some(err.as_ref()),
            _ => None,
        }
    }
}

impl From<dyn_rt_comrak_markdown::MarkdownError> for MdDirectiveError {
    fn from(err: dyn_rt_comrak_markdown::MarkdownError) -> Self {
        MdDirectiveError::Markdown {
            message: err.to_string(),
        }
    }
}
