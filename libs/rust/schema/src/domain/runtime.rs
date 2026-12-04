//! The [`SchemaRuntime`] PORT (consumer-facing execution): brings the
//! provider ([`super::provider::SchemaProvider`]) plus the execution use
//! cases together. Its use cases are default methods on the port: `validate_at`
//! / `convert_at` run the registry entries for ONE concrete path;
//! `has_converter_at` / `has_validator_at` are the sync lookups the walks and
//! manipulation's `set` use to decide whether to fall back to the TypeInfo
//! default.
//!
//! Matching is closest-first by path score (exact > wildcard > descent >
//! root-level); the EXPLICIT default slot (`default_reference`) is tried last
//! only when `include_default` is set. `try_all` (conversion) walks down to
//! lesser matches when an attempt fails; `all_matches` (validation) runs every
//! match and aggregates errors.

use async_trait::async_trait;
use dyn_rt_jsonpath::domain::RecursiveDescentSegments;
use dyn_rt_reflect::{EntityMap, Reflect, entity_map};

use super::error::SchemaError;
use super::provider::SchemaProvider;
use super::reference::{
    ConvertOptions, ValidateOptions, ValidationOutcome, entry_args, is_invalid, result_value,
};
use dyn_rt_jsonpath_notebook::domain::PathContentsService;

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
        let to_run = validator_refs(registry, path, options);
        let mut outcome = ValidationOutcome::default();
        for reference in to_run {
            let args = entry_args(path, data);
            match registry.runtime().run_with_args(&reference, &args).await {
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

    /// `validate_at` with streaming: identical, but each entry execution
    /// streams its outputs as [`EventSink`](dyn_rt_notebook_runtime::domain::ports::channel::EventSink)
    /// events into `sink` (see `PathContentsService::run_at_events`).
    async fn validate_at_events(
        &self,
        path: &RecursiveDescentSegments,
        data: &dyn Reflect,
        options: &ValidateOptions,
        sink: &dyn dyn_rt_notebook_runtime::domain::ports::channel::EventSink,
    ) -> Result<ValidationOutcome, SchemaError> {
        let registry = self.provider().validators();
        let to_run = validator_refs(registry, path, options);
        let mut outcome = ValidationOutcome::default();
        for reference in to_run {
            let args = entry_args(path, data);
            match registry
                .runtime()
                .run_with_args_events(&reference, &args, sink)
                .await
            {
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
        let refs = converter_refs(registry, path, options);
        if refs.is_empty() {
            return Err(SchemaError::NoConverter {
                path: path.to_string(),
            });
        }
        let limit = if options.try_all { refs.len() } else { 1 };
        let mut attempts: Vec<String> = Vec::new();
        for reference in refs.iter().take(limit) {
            let args = entry_args(path, value);
            match registry.runtime().run_with_args(reference, &args).await {
                Ok(result) => return Ok(result_value(result)),
                Err(err) => attempts.push(err.to_string()),
            }
        }
        Err(SchemaError::ConversionFailed {
            path: path.to_string(),
            attempts,
        })
    }

    /// `convert_at` with streaming: identical, but each entry execution
    /// streams its outputs as [`EventSink`](dyn_rt_notebook_runtime::domain::ports::channel::EventSink)
    /// events into `sink` (see `PathContentsService::run_at_events`).
    async fn convert_at_events(
        &self,
        path: &RecursiveDescentSegments,
        value: &dyn Reflect,
        options: &ConvertOptions,
        sink: &dyn dyn_rt_notebook_runtime::domain::ports::channel::EventSink,
    ) -> Result<Box<dyn Reflect>, SchemaError> {
        let registry = self.provider().converters();
        let refs = converter_refs(registry, path, options);
        if refs.is_empty() {
            return Err(SchemaError::NoConverter {
                path: path.to_string(),
            });
        }
        let limit = if options.try_all { refs.len() } else { 1 };
        let mut attempts: Vec<String> = Vec::new();
        for reference in refs.iter().take(limit) {
            let args = entry_args(path, value);
            match registry
                .runtime()
                .run_with_args_events(reference, &args, sink)
                .await
            {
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

/// The validator references to run for `path` per `options`: every match when
/// `all_matches`, else the best; the explicit default last (or alone) when
/// `include_default`.
fn validator_refs(
    registry: &dyn PathContentsService,
    path: &RecursiveDescentSegments,
    options: &ValidateOptions,
) -> Vec<EntityMap> {
    let matches = registry.references_at(path);
    let mut to_run: Vec<EntityMap> = Vec::new();
    if options.all_matches {
        to_run.extend(matches.iter().map(|(entry, _)| entry.value.clone()));
    } else if let Some((entry, _)) = matches.first() {
        to_run.push(entry.value.clone());
    }
    if options.include_default {
        if let Some(default) = registry.default_reference() {
            // the default is a fallback: alone when nothing matched, last
            // when all_matches walks everything
            if to_run.is_empty() || options.all_matches {
                to_run.push(default.clone());
            }
        }
    }
    to_run
}

/// The converter references to run for `path` per `options`, score-ordered
/// with the explicit default last when `include_default`.
fn converter_refs(
    registry: &dyn PathContentsService,
    path: &RecursiveDescentSegments,
    options: &ConvertOptions,
) -> Vec<EntityMap> {
    let matches = registry.references_at(path);
    let mut refs: Vec<EntityMap> = matches
        .iter()
        .map(|(entry, _)| entry.value.clone())
        .collect();
    if options.include_default {
        if let Some(default) = registry.default_reference() {
            refs.push(default.clone());
        }
    }
    refs
}
