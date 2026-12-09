//! One closed error enum for the jsonpath-router-kernel module (ADR 0002).

use std::fmt;

/// Errors raised by the jsonpath-router-kernel module.
#[derive(Debug)]
#[non_exhaustive]
pub enum JsonPathRouterError {
    /// The code-cell markdown failed to parse/render.
    Markdown { message: String },
    /// The lookup payload could not be parsed, lacks a string `key`, no
    /// lookup directive is addressed to this kernel, or the op path is
    /// unknown under `dynrt://jsonpath-router-kernel/`.
    LookupParse { message: String },
    /// No registered JSONPath pattern matches the lookup `key`.
    UnknownReference { key: String },
    /// The kernel was launched without a `KernelRouter` wired (call
    /// `wire_router` after composing the server).
    NoRouter,
    /// An underlying adapter failed.
    Adapter(Box<dyn std::error::Error>),
}

impl fmt::Display for JsonPathRouterError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            JsonPathRouterError::Markdown { message } => write!(f, "markdown error: {message}"),
            JsonPathRouterError::LookupParse { message } => {
                write!(f, "lookup parse error: {message}")
            }
            JsonPathRouterError::UnknownReference { key } => {
                write!(f, "no reference matches key '{key}'")
            }
            JsonPathRouterError::NoRouter => {
                write!(
                    f,
                    "jsonpath-router-kernel has no router wired (call wire_router)"
                )
            }
            JsonPathRouterError::Adapter(err) => {
                write!(f, "jsonpath-router-kernel adapter failed: {err}")
            }
        }
    }
}

impl std::error::Error for JsonPathRouterError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            JsonPathRouterError::Adapter(err) => Some(err.as_ref()),
            _ => None,
        }
    }
}

impl From<dyn_rt_md_directive::MdDirectiveError> for JsonPathRouterError {
    fn from(err: dyn_rt_md_directive::MdDirectiveError) -> Self {
        JsonPathRouterError::Markdown {
            message: err.to_string(),
        }
    }
}

impl From<dyn_rt_jsonpath::PathRegistryError> for JsonPathRouterError {
    fn from(err: dyn_rt_jsonpath::PathRegistryError) -> Self {
        JsonPathRouterError::LookupParse {
            message: err.to_string(),
        }
    }
}
