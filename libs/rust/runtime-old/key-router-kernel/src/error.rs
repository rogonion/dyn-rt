//! One closed error enum for the key-router-kernel module (ADR 0002).

use std::fmt;

/// Errors raised by the key-router-kernel module.
#[derive(Debug)]
#[non_exhaustive]
pub enum KeyRouterError {
    /// The code-cell markdown failed to parse/render.
    Markdown { message: String },
    /// The lookup payload could not be parsed, lacks a `key`, no lookup
    /// directive is addressed to this kernel, or the op path is unknown under
    /// `dynrt://key-router-kernel/`.
    LookupParse { message: String },
    /// The lookup `type` names no registered lookup processor.
    UnknownProcessor { processor_type: String },
    /// No registered entry matches the lookup `key` under its processor.
    UnknownReference { key: String },
    /// A key failed processor canonicalization, or registration collided
    /// (duplicate canonical key / name under `FailIfExists`).
    Registry { message: String },
    /// The kernel was launched without a `KernelRouter` wired (call
    /// `wire_router` after composing the server).
    NoRouter,
    /// A directive body failed to (de)serialize as its declared format, or a
    /// resolved directive's URI is not absolute (typed builders in
    /// `adapters/directives.rs`, `ResolvedDirective::to_directive`).
    Payload { message: String },
    /// An underlying adapter failed.
    Adapter(Box<dyn std::error::Error>),
}

impl fmt::Display for KeyRouterError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            KeyRouterError::Markdown { message } => write!(f, "markdown error: {message}"),
            KeyRouterError::LookupParse { message } => {
                write!(f, "lookup parse error: {message}")
            }
            KeyRouterError::UnknownProcessor { processor_type } => {
                write!(f, "unknown lookup processor type: '{processor_type}'")
            }
            KeyRouterError::UnknownReference { key } => {
                write!(f, "no reference matches key '{key}'")
            }
            KeyRouterError::Registry { message } => write!(f, "registry error: {message}"),
            KeyRouterError::Payload { message } => {
                write!(f, "directive payload error: {message}")
            }
            KeyRouterError::NoRouter => {
                write!(
                    f,
                    "key-router-kernel has no router wired (call wire_router)"
                )
            }
            KeyRouterError::Adapter(err) => {
                write!(f, "key-router-kernel adapter failed: {err}")
            }
        }
    }
}

impl std::error::Error for KeyRouterError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            KeyRouterError::Adapter(err) => Some(err.as_ref()),
            _ => None,
        }
    }
}

impl From<dyn_rt_md_directive::MdDirectiveError> for KeyRouterError {
    fn from(err: dyn_rt_md_directive::MdDirectiveError) -> Self {
        KeyRouterError::Markdown {
            message: err.to_string(),
        }
    }
}

impl From<dyn_rt_jsonpath::PathRegistryError> for KeyRouterError {
    fn from(err: dyn_rt_jsonpath::PathRegistryError) -> Self {
        KeyRouterError::Registry {
            message: err.to_string(),
        }
    }
}
