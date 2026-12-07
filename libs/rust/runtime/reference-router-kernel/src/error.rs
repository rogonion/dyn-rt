//! One closed error enum for the reference-router-kernel module (ADR 0002).

use std::fmt;

/// Errors raised by the reference-router-kernel module.
#[derive(Debug)]
#[non_exhaustive]
pub enum ReferenceRouterError {
    /// The code-cell markdown failed to parse.
    Markdown { message: String },
    /// The lookup snippet could not be parsed (missing/invalid fields).
    LookupParse { message: String },
    /// No `reference_db_type` in the lookup AND no default db configured.
    NoDefaultDb,
    /// The named provider is not registered in the ReferenceRegistry.
    UnknownDbType { db_type: String, known: Vec<String> },
    /// No reference matched the lookup key.
    UnknownReference { key: String },
    /// The lookup names a db type but the provider-params section is missing.
    MissingProviderSection { section: String },
    /// A reference could not be turned into an execution (missing code /
    /// notebook+cell_id, no kernel, contents unavailable).
    ResolveFailed { message: String },
    /// An underlying adapter failed.
    Adapter(Box<dyn std::error::Error>),
}

impl fmt::Display for ReferenceRouterError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ReferenceRouterError::Markdown { message } => write!(f, "markdown error: {message}"),
            ReferenceRouterError::LookupParse { message } => {
                write!(f, "lookup parse error: {message}")
            }
            ReferenceRouterError::NoDefaultDb => {
                write!(
                    f,
                    "no reference_db_type in lookup and no default db configured"
                )
            }
            ReferenceRouterError::UnknownDbType { db_type, known } => write!(
                f,
                "unknown reference_db_type '{db_type}' (registered: {known:?})"
            ),
            ReferenceRouterError::UnknownReference { key } => {
                write!(f, "no reference matches key '{key}'")
            }
            ReferenceRouterError::MissingProviderSection { section } => write!(
                f,
                "lookup names the db type but the provider-params section '{section}' is missing"
            ),
            ReferenceRouterError::ResolveFailed { message } => {
                write!(f, "reference resolve failed: {message}")
            }
            ReferenceRouterError::Adapter(err) => {
                write!(f, "reference-router-kernel adapter failed: {err}")
            }
        }
    }
}

impl std::error::Error for ReferenceRouterError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            ReferenceRouterError::Adapter(err) => Some(err.as_ref()),
            _ => None,
        }
    }
}
