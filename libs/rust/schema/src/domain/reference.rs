//! The shared ENTRY CONTRACT of the schema module (ADR 0014) — the vocabulary
//! every registry entry (a converter/validator handler) agrees on, like
//! jsonpath-notebook's `domain::reference`:
//!
//! Entry conventions: every entry is a jsonpath-notebook locator reference
//! executed via `run_with_args(reference, entry_args(path, value))` — args
//! carry `value` (the data at the path) and `path` (canonical JSONPath). A
//! validator returns `Ok(entity)` (invalid when the entity carries
//! `valid: false`; its `errors` are collected) or `Err` (recorded as an
//! error). A converter returns `Ok(entity)` whose `value` prop is the
//! converted value (else the whole entity — [`result_value`]).

use dyn_rt_jsonpath::domain::RecursiveDescentSegments;
use dyn_rt_reflect::{EntityMap, Reflect, box_reflect, entity_map};

/// The args every registry entry (a notebook handler) receives at a concrete
/// path: `value` (the data) and `path` (canonical JSONPath string).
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

/// Is the result entity of a validator entry an explicit invalid?
pub fn is_invalid(result: &EntityMap) -> bool {
    result
        .get("valid")
        .and_then(|v| v.reflect_as_any().downcast_ref::<bool>())
        .copied()
        == Some(false)
}

/// Options for [`super::runtime::SchemaRuntime::validate_at`].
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

/// Options for [`super::runtime::SchemaRuntime::convert_at`].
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
