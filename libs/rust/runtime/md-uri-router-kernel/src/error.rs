//! One closed error enum for the md-uri-router-kernel module (ADR 0002).

use std::fmt;

/// Errors raised by the md-uri-router-kernel module.
#[derive(Debug)]
#[non_exhaustive]
pub enum MdUriRouterKernelError {
    /// The code-cell markdown failed to parse/render.
    Markdown { message: String },
    /// No kernel could be resolved: the cell has no (un-stamped) directive, or
    /// no registry entry matches the first un-stamped directive's URI + format.
    NoMatchingKernel { message: String },
    /// The resolved kernel is the router's own spec — routing there would
    /// recurse.
    SelfRoute { name: String },
    /// A uri pattern string failed to parse (registry registration).
    InvalidPattern { value: String, message: String },
    /// A registry registration declared neither a uri pattern nor a format.
    InvalidRegistration { message: String },
    /// An underlying adapter failed.
    Adapter(Box<dyn std::error::Error>),
}

impl fmt::Display for MdUriRouterKernelError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            MdUriRouterKernelError::Markdown { message } => write!(f, "markdown error: {message}"),
            MdUriRouterKernelError::NoMatchingKernel { message } => {
                write!(f, "no kernel matches the cell: {message}")
            }
            MdUriRouterKernelError::SelfRoute { name } => {
                write!(
                    f,
                    "md-uri-router-kernel cannot route to its own spec: {name}"
                )
            }
            MdUriRouterKernelError::InvalidPattern { value, message } => {
                write!(f, "invalid uri pattern {value:?}: {message}")
            }
            MdUriRouterKernelError::InvalidRegistration { message } => {
                write!(f, "invalid registry registration: {message}")
            }
            MdUriRouterKernelError::Adapter(err) => {
                write!(f, "md-uri-router-kernel adapter failed: {err}")
            }
        }
    }
}

impl std::error::Error for MdUriRouterKernelError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            MdUriRouterKernelError::Adapter(err) => Some(err.as_ref()),
            _ => None,
        }
    }
}

impl From<dyn_rt_comrak_markdown::MarkdownError> for MdUriRouterKernelError {
    fn from(err: dyn_rt_comrak_markdown::MarkdownError) -> Self {
        MdUriRouterKernelError::Markdown {
            message: err.to_string(),
        }
    }
}

impl From<dyn_rt_md_directive::MdDirectiveError> for MdUriRouterKernelError {
    fn from(err: dyn_rt_md_directive::MdDirectiveError) -> Self {
        MdUriRouterKernelError::Markdown {
            message: err.to_string(),
        }
    }
}

impl From<dyn_rt_uri_matcher::UriPatternError> for MdUriRouterKernelError {
    fn from(err: dyn_rt_uri_matcher::UriPatternError) -> Self {
        MdUriRouterKernelError::InvalidPattern {
            value: String::new(),
            message: err.to_string(),
        }
    }
}
