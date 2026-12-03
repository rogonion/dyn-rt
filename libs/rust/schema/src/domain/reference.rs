//! The SHARED entry contract of the schema module (ADR 0014, role split per
//! ADR 0018 amendment 5) — like path-notebook's `domain::reference`: the
//! vocabulary every registry entry (a converter/validator handler) agrees on,
//! plus the module's error enum.
//!
//! Entry conventions: every entry is a path-notebook reference executed via
//! the registry's `ReferenceExecutor` — args carry `value` (the data at the
//! path) and `path` (canonical JSONPath) via [`entry_args`]. A validator
//! returns `Ok(entity)` (invalid when the entity carries `valid: false`) or
//! `Err`; a converter returns `Ok(entity)` whose `value` prop is the
//! converted value (else the whole entity — see [`result_value`]).

use std::fmt;

use dyn_rt_path::RecursiveDescentSegments;
use dyn_rt_reflect::{EntityMap, Reflect, box_reflect, entity_map};

// -- the module error enum (ADR 0002) ------------------------------------------

/// The closed error enum for the schema module (ADR 0002: one base error enum
/// per module core, `#[non_exhaustive]`; adapters extend it via the `Adapter`
/// variant, chained through `std::error::Error::source()`).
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

// -- the entry contract ----------------------------------------------------------

/// The args every registry entry (a handler) receives at a concrete path:
/// `value` (the data) and `path` (canonical JSONPath string).
pub fn entry_args(path: &RecursiveDescentSegments, value: &dyn Reflect) -> EntityMap {
    entity_map! {
        "value" => value.reflect_clone(),
        "path" => path.to_string(),
    }
}

/// Extract the converted value from a converter's result entity: the `value`
/// prop when present, else the whole entity.
pub fn result_value(result: EntityMap) -> Box<dyn Reflect> {
    match result.get("value") {
        Some(value) => value.reflect_clone(),
        None => box_reflect(result),
    }
}

/// Options for [`super::client::SchemaRuntime::validate_at`].
#[derive(Debug, Clone, Default)]
pub struct ValidateOptions {
    /// Run EVERY matching entry (score order, default last) and aggregate
    /// errors. Default `false`: only the best match runs.
    pub all_matches: bool,
    /// Include the explicit default entry (last) when set.
    pub include_default: bool,
}

impl ValidateOptions {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn all_matches(mut self, value: bool) -> Self {
        self.all_matches = value;
        self
    }

    pub fn include_default(mut self, value: bool) -> Self {
        self.include_default = value;
        self
    }
}

/// Options for [`super::client::SchemaRuntime::convert_at`].
#[derive(Debug, Clone, Default)]
pub struct ConvertOptions {
    /// Walk down to lesser matches (and the default) when a conversion attempt
    /// fails. Default `false`: only the best match is tried.
    pub try_all: bool,
    /// Include the explicit default entry (last) when set.
    pub include_default: bool,
}

impl ConvertOptions {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn try_all(mut self, value: bool) -> Self {
        self.try_all = value;
        self
    }

    pub fn include_default(mut self, value: bool) -> Self {
        self.include_default = value;
        self
    }
}

/// The outcome of a validation: the collected error entities (empty = valid).
#[derive(Debug, Clone, Default)]
pub struct ValidationOutcome {
    pub errors: Vec<EntityMap>,
}

impl ValidationOutcome {
    pub fn valid(&self) -> bool {
        self.errors.is_empty()
    }
}
