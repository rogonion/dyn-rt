//! The closed error enum for the schema module (ADR 0002: one base error enum
//! per module core, `#[non_exhaustive]`; adapters extend it via the `Adapter`
//! variant, chained through `std::error::Error::source()`).

use std::fmt;

#[derive(Debug)]
#[non_exhaustive]
pub enum SchemaError {
    /// No converter entry matched the path and no default was triggered.
    NoConverter { path: String },
    /// Converter attempts failed; `attempts` lists the errors in score order
    /// (all of them when `try_all` was set, else the single best match's).
    ConversionFailed { path: String, attempts: Vec<String> },
    /// A validator entry reported the value invalid (or failed to run).
    ValidationFailed { path: String, message: String },
    /// A registry entry reference could not be located or executed.
    ExecutionFailed { path: String, message: String },
    /// The JSONPath itself is invalid.
    InvalidPath { message: String },
    /// Deserialization from an external format failed (adapters only).
    DeserializationFailed { message: String },
    /// Adapter extension point: box any adapter error here.
    Adapter(Box<dyn std::error::Error>),
}

impl fmt::Display for SchemaError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SchemaError::NoConverter { path } => {
                write!(
                    f,
                    "no converter registered at '{path}' (and no default triggered)"
                )
            }
            SchemaError::ConversionFailed { path, attempts } => {
                write!(
                    f,
                    "conversion failed at '{path}' after {} attempt(s): {}",
                    attempts.len(),
                    attempts.join("; ")
                )
            }
            SchemaError::ValidationFailed { path, message } => {
                write!(f, "validation failed at '{path}': {message}")
            }
            SchemaError::ExecutionFailed { path, message } => {
                write!(f, "entry execution failed at '{path}': {message}")
            }
            SchemaError::InvalidPath { message } => write!(f, "invalid path: {message}"),
            SchemaError::DeserializationFailed { message } => {
                write!(f, "deserialization failed: {message}")
            }
            SchemaError::Adapter(err) => write!(f, "adapter error: {err}"),
        }
    }
}

impl std::error::Error for SchemaError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            SchemaError::Adapter(err) => Some(&**err),
            _ => None,
        }
    }
}
