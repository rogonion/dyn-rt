//! Domain ports (ADR 0014): the schema module collapsed to **converter and
//! validator registries keyed by JSONPath**. Both registries are
//! [`PathNotebookRegistry`]s (path-notebook, ADR 0013) — a
//! `PathRegistry<EntityMap>` of locator references plus the notebook runtime
//! that executes them.
//!
//! - [`SchemaProvider`] supplies the two registries (with setters, so callers
//!   can override them — e.g. the metadatamodel supplies its own).
//! - [`SchemaRuntime`] brings provider + execution together. Its use cases are
//!   default methods on the port: `validate_at` / `convert_at` run the
//!   registry entries for ONE concrete path; `has_converter_at` /
//!   `has_validator_at` are the sync lookups the walks and manipulation's `set`
//!   use to decide whether to fall back to the TypeInfo default.
//!
//! Matching is closest-first by path score (exact > wildcard > descent >
//! root-level); the EXPLICIT default slot (`default_reference`) is tried last
//! only when `include_default` is set. `try_all` (conversion) walks down to
//! lesser matches when an attempt fails; `all_matches` (validation) runs every
//! match and aggregates errors.
//!
//! Entry (handler) conventions: every entry is a locator reference executed
//! via the registry's `ReferenceExecutor` (an execute_request frame) — args carry
//! `value` (the data at the path) and `path` (canonical JSONPath). A validator
//! returns `Ok(entity)` (invalid when the entity carries `valid: false`; its
//! `errors` are collected) or `Err` (recorded as an error). A converter returns
//! `Ok(entity)` whose `value` prop is the converted value (else the whole
//! entity).

use async_trait::async_trait;
use dyn_rt_path::domain::RecursiveDescentSegments;
use dyn_rt_path_notebook::domain::PathNotebookRegistry;
use dyn_rt_reflect::{EntityMap, Reflect, entity_map};

use crate::error::SchemaError;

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
        None => dyn_rt_reflect::box_reflect(result),
    }
}

/// Is the result entity of a validator entry an explicit invalid?
fn is_invalid(result: &EntityMap) -> bool {
    result
        .get("valid")
        .and_then(|v| v.reflect_as_any().downcast_ref::<bool>())
        .copied()
        == Some(false)
}

/// Options for [`SchemaRuntime::validate_at`].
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

/// Options for [`SchemaRuntime::convert_at`].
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

/// Port: supplies the validator and converter registries. Both are
/// path-notebook registries (`PathRegistry<EntityMap>` of references +
/// the executing `ReferenceExecutor`); the metadatamodel supplies its own.
pub trait SchemaProvider {
    fn validators(&self) -> &dyn PathNotebookRegistry;

    fn converters(&self) -> &dyn PathNotebookRegistry;

    fn set_validators(&mut self, validators: Box<dyn PathNotebookRegistry>);

    fn set_converters(&mut self, converters: Box<dyn PathNotebookRegistry>);
}

/// Port: the schema runtime — a provider plus the execution use cases.
///
/// The use cases are default methods on the port (like ADR 0011/0013); the
/// tree walks live in `application::walk`.
#[async_trait(?Send)]
pub trait SchemaRuntime {
    fn provider(&self) -> &dyn SchemaProvider;

    fn set_provider(&mut self, provider: Box<dyn SchemaProvider>);

    /// Sync lookup: does the converter registry have any entry for `path`
    /// (including the explicit default when `include_default`)?
    fn has_converter_at(&self, path: &RecursiveDescentSegments, include_default: bool) -> bool {
        let registry = self.provider().converters();
        !registry.references_at(path).is_empty()
            || (include_default && registry.default_reference().is_some())
    }

    /// Sync lookup: does the validator registry have any entry for `path`?
    fn has_validator_at(&self, path: &RecursiveDescentSegments, include_default: bool) -> bool {
        let registry = self.provider().validators();
        !registry.references_at(path).is_empty()
            || (include_default && registry.default_reference().is_some())
    }

    /// Validate `data` at the concrete `path`: run the validator entries
    /// score-ordered (best first; all of them when `all_matches`, plus the
    /// default last when `include_default`). No entries at all = vacuously
    /// valid.
    async fn validate_at(
        &self,
        path: &RecursiveDescentSegments,
        data: &dyn Reflect,
        options: &ValidateOptions,
    ) -> Result<ValidationOutcome, SchemaError> {
        let registry = self.provider().validators();
        let matches = registry.references_at(path);
        let mut to_run: Vec<&EntityMap> = Vec::new();
        if options.all_matches {
            to_run.extend(matches.iter().map(|(entry, _)| &entry.value));
        } else if let Some((entry, _)) = matches.first() {
            to_run.push(&entry.value);
        }
        if options.include_default {
            if let Some(default) = registry.default_reference() {
                // the default is a fallback: alone when nothing matched, last
                // when all_matches walks everything
                if to_run.is_empty() || options.all_matches {
                    to_run.push(default);
                }
            }
        }
        let mut outcome = ValidationOutcome::default();
        for reference in to_run {
            let args = entry_args(path, data);
            match registry.executor().execute(reference, Some(&args)).await {
                Ok(result) => {
                    if is_invalid(&result) {
                        outcome.errors.push(result);
                    }
                }
                Err(err) => {
                    outcome.errors.push(entity_map! {
                        "error" => err.to_string(),
                        "path" => path.to_string(),
                    });
                }
            }
        }
        Ok(outcome)
    }

    /// Convert `value` at the concrete `path`: run the converter entries
    /// score-ordered (best first; walk down when `try_all`; default last when
    /// `include_default`). First success wins. No entry at all is a
    /// [`SchemaError::NoConverter`]; failed attempts aggregate into
    /// [`SchemaError::ConversionFailed`].
    async fn convert_at(
        &self,
        path: &RecursiveDescentSegments,
        value: &dyn Reflect,
        options: &ConvertOptions,
    ) -> Result<Box<dyn Reflect>, SchemaError> {
        let registry = self.provider().converters();
        let matches = registry.references_at(path);
        let mut refs: Vec<&EntityMap> = matches.iter().map(|(entry, _)| &entry.value).collect();
        if options.include_default {
            if let Some(default) = registry.default_reference() {
                refs.push(default);
            }
        }
        if refs.is_empty() {
            return Err(SchemaError::NoConverter {
                path: path.to_string(),
            });
        }
        let limit = if options.try_all { refs.len() } else { 1 };
        let mut attempts: Vec<String> = Vec::new();
        for reference in refs.iter().take(limit) {
            let args = entry_args(path, value);
            match registry.executor().execute(reference, Some(&args)).await {
                Ok(result) => return Ok(result_value(result)),
                Err(err) => attempts.push(err.to_string()),
            }
        }
        Err(SchemaError::ConversionFailed {
            path: path.to_string(),
            attempts,
        })
    }
}
