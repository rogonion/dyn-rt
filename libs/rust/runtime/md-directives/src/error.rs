//! One closed error enum for the md-directives module (ADR 0002).

use std::fmt;

/// Errors raised by the md-directives module.
#[derive(Debug)]
#[non_exhaustive]
pub enum MdDirectivesError {
    /// The code-cell markdown failed to parse/render.
    Markdown { message: String },
    /// A directive was malformed (e.g. an invalid key).
    Directive { message: String },
    /// A payload could not be DESERIALIZED as its declared format.
    PayloadParse { format: String, message: String },
    /// A value could not be SERIALIZED as its declared format.
    PayloadSerialize { format: String, message: String },
    /// An underlying adapter failed.
    Adapter(Box<dyn std::error::Error>),
}

impl fmt::Display for MdDirectivesError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            MdDirectivesError::Markdown { message } => write!(f, "markdown error: {message}"),
            MdDirectivesError::Directive { message } => write!(f, "directive error: {message}"),
            MdDirectivesError::PayloadParse { format, message } => {
                write!(f, "payload parse error ({format}): {message}")
            }
            MdDirectivesError::PayloadSerialize { format, message } => {
                write!(f, "payload serialize error ({format}): {message}")
            }
            MdDirectivesError::Adapter(err) => write!(f, "md-directives adapter failed: {err}"),
        }
    }
}

impl std::error::Error for MdDirectivesError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            MdDirectivesError::Adapter(err) => Some(err.as_ref()),
            _ => None,
        }
    }
}

impl From<dyn_rt_comrak_markdown::MarkdownError> for MdDirectivesError {
    fn from(err: dyn_rt_comrak_markdown::MarkdownError) -> Self {
        MdDirectivesError::Markdown {
            message: err.to_string(),
        }
    }
}
