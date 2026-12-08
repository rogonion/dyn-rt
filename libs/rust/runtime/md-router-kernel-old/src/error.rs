//! One closed error enum for the md-router-kernel module (ADR 0002).

use std::fmt;

/// Errors raised by the md-router-kernel module.
#[derive(Debug)]
#[non_exhaustive]
pub enum MdRouterKernelError {
    /// The code-cell markdown failed to parse/render.
    Markdown { message: String },
    /// A directive was malformed (e.g. an empty key).
    Directive { message: String },
    /// The kernel-configuration snippet could not be parsed as its declared
    /// format (toml/json/yaml).
    ConfigParse { format: String, message: String },
    /// A directive definition could not be SERIALIZED as its declared format
    /// (toml/json/yaml) in adapters::directive_serde.
    DirectiveSerialize { format: String, message: String },
    /// No kernelspec matches the cell's kernel request and no default kernel
    /// is configured.
    NoMatchingKernel { message: String },
    /// The kernel request names the md-router-kernel's own spec — routing there
    /// would recurse.
    SelfRoute { name: String },
    /// The incoming message already carries a proxy stamp — it was routed by
    /// an md-router-kernel instance already (possibly another one in a distributed
    /// setup); proxying again would loop.
    AlreadyProxied { by: String },
    /// An underlying adapter failed.
    Adapter(Box<dyn std::error::Error>),
}

impl fmt::Display for MdRouterKernelError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            MdRouterKernelError::Markdown { message } => write!(f, "markdown error: {message}"),
            MdRouterKernelError::Directive { message } => write!(f, "directive error: {message}"),
            MdRouterKernelError::ConfigParse { format, message } => {
                write!(f, "kernel config parse error ({format}): {message}")
            }
            MdRouterKernelError::DirectiveSerialize { format, message } => {
                write!(f, "directive serialize error ({format}): {message}")
            }
            MdRouterKernelError::NoMatchingKernel { message } => {
                write!(f, "no kernelspec matches the kernel request: {message}")
            }
            MdRouterKernelError::SelfRoute { name } => {
                write!(f, "md-router-kernel cannot route to its own spec: {name}")
            }
            MdRouterKernelError::AlreadyProxied { by } => {
                write!(
                    f,
                    "message was already proxied by md-router-kernel instance {by}; refusing to proxy again"
                )
            }
            MdRouterKernelError::Adapter(err) => {
                write!(f, "md-router-kernel adapter failed: {err}")
            }
        }
    }
}

impl std::error::Error for MdRouterKernelError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            MdRouterKernelError::Adapter(err) => Some(err.as_ref()),
            _ => None,
        }
    }
}

impl From<dyn_rt_comrak_markdown::MarkdownError> for MdRouterKernelError {
    fn from(err: dyn_rt_comrak_markdown::MarkdownError) -> Self {
        MdRouterKernelError::Markdown {
            message: err.to_string(),
        }
    }
}

impl From<dyn_rt_md_directive_old::MdDirectivesError> for MdRouterKernelError {
    fn from(err: dyn_rt_md_directive_old::MdDirectivesError) -> Self {
        match err {
            dyn_rt_md_directive_old::MdDirectivesError::Markdown { message } => {
                MdRouterKernelError::Markdown { message }
            }
            other => MdRouterKernelError::Directive {
                message: other.to_string(),
            },
        }
    }
}
