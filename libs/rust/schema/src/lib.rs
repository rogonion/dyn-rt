//! dyn-rt schema module (ADR 0014, role split per ADR 0018 amendment 5): the
//! schema is no longer an entity tree — it is **converter and validator
//! registries keyed by JSONPath**, executed through path-notebook.
//!
//! Layers per ADR 0002/0007, grouped by ROLE like jupyter-notebook-runtime:
//! - `domain/`: `reference` — the shared entry contract (`entry_args` /
//!   `result_value`, the options + outcome types) and the `SchemaError` enum;
//!   `server` — the `SchemaProvider` port (supplies the two registries, both
//!   `PathNotebookRegistry` path-notebook registries of references);
//!   `client` — the `SchemaRuntime` port: `validate_at` / `convert_at` per
//!   concrete path + the sync `has_*_at` lookups, default methods on the
//!   port; `kernel` — how ONE entry executes (`run_validator_entry` /
//!   `run_converter_entry`). Execution goes through the registries'
//!   `ReferenceExecutor`, so entries run REMOTELY (frames through a server to
//!   a kernel) or LOCALLY (in-process fn call) depending on the plugged
//!   executor. Registry matching is closest-first by path score (exact >
//!   wildcard > descent > root-level), with the EXPLICIT default slot tried
//!   last when `include_default` is set; `try_all` walks down to lesser
//!   matches when a conversion fails.
//! - `application/`: `client/` — the tree walks (`validate_tree` /
//!   `convert_tree`): a static recursive walk over collection kinds that
//!   invokes the registry step at each concrete path; `kernel/` — the local
//!   fallback over pure `TypeInfo` (`convert_by_type_info` /
//!   `validate_by_type_info`).
//! - `adapters/`: `server/` — `composed` (`ComposedSchemaProvider` /
//!   `ComposedSchemaRuntime`); `client/` — `deser` (text formats, feature
//!   `deser` — the only place serde may be imported).

pub mod adapters;
pub mod application;
pub mod domain;

#[cfg(feature = "deser")]
pub use adapters::client::deser::{from_json_str, from_toml_str, from_yaml_str};
pub use adapters::{ComposedSchemaProvider, ComposedSchemaRuntime};
pub use application::{convert_by_type_info, convert_tree, validate_by_type_info, validate_tree};
pub use domain::{
    ConvertOptions, SchemaError, SchemaProvider, SchemaRuntime, ValidateOptions, ValidationOutcome,
    entry_args, is_invalid, result_value, run_converter_entry, run_validator_entry,
};
