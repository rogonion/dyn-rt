//! The CLIENT/consumer face of schema (role split per ADR 0018 amendment 5):
//! the [`SchemaRuntime`] port — the use cases consumers call (`validate_at` /
//! `convert_at` / the sync `has_*_at` lookups). Schema plays the CLIENT role
//! toward path-notebook: it resolves entries in the provider's registries and
//! drives them through the registries' `ReferenceExecutor` — remote or local,
//! whichever executor is plugged in.
//!
//! Matching is closest-first by path score (exact > wildcard > descent >
//! root-level); the EXPLICIT default slot (`default_reference`) is tried last
//! only when `include_default` is set. `try_all` (conversion) walks down to
//! lesser matches when an attempt fails; `all_matches` (validation) runs every
//! match and aggregates errors.

use async_trait::async_trait;
use dyn_rt_path::RecursiveDescentSegments;
use dyn_rt_reflect::{EntityMap, Reflect};

use super::kernel::{run_converter_entry, run_validator_entry};
use super::reference::{ConvertOptions, SchemaError, ValidateOptions, ValidationOutcome};
use super::server::SchemaProvider;

/// Port: the schema runtime — a provider plus the execution use cases.
///
/// The use cases are default methods on the port (like ADR 0011/0013); the
/// tree walks live in `application::client::walk`.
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
            if let Some(error) = run_validator_entry(registry, path, data, reference).await {
                outcome.errors.push(error);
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
            match run_converter_entry(registry, path, value, reference).await {
                Ok(converted) => return Ok(converted),
                Err(err) => attempts.push(err),
            }
        }
        Err(SchemaError::ConversionFailed {
            path: path.to_string(),
            attempts,
        })
    }
}
