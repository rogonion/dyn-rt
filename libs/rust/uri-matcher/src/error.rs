//! One closed error enum for the uri-matcher module (ADR 0002).

use std::fmt;

/// Errors raised while parsing a URI pattern.
#[derive(Debug)]
#[non_exhaustive]
pub enum UriPatternError {
    /// The scheme part is neither a valid scheme nor `*`.
    InvalidScheme { value: String },
    /// A chunk (authority / opaque / segment) has invalid literal characters
    /// for its component, or an empty `{}` alternation.
    InvalidChunk {
        component: &'static str,
        value: String,
    },
    /// A path segment pattern is malformed (e.g. `**` inside a segment).
    InvalidSegment { value: String },
    /// The `?query` / `#fragment` part has invalid characters.
    InvalidQueryOrFragment { value: String },
    /// An underlying adapter failed.
    Adapter(Box<dyn std::error::Error>),
}

impl fmt::Display for UriPatternError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            UriPatternError::InvalidScheme { value } => {
                write!(
                    f,
                    "invalid pattern scheme (expected scheme or '*'): {value:?}"
                )
            }
            UriPatternError::InvalidChunk { component, value } => {
                write!(f, "invalid {component} chunk: {value:?}")
            }
            UriPatternError::InvalidSegment { value } => {
                write!(f, "invalid path segment pattern: {value:?}")
            }
            UriPatternError::InvalidQueryOrFragment { value } => {
                write!(f, "invalid pattern query/fragment: {value:?}")
            }
            UriPatternError::Adapter(err) => write!(f, "uri-matcher adapter failed: {err}"),
        }
    }
}

impl std::error::Error for UriPatternError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            UriPatternError::Adapter(err) => Some(err.as_ref()),
            _ => None,
        }
    }
}
