//! Well-known key names for the nbformat/dyn-rt boundary (ADR 0011).
//! Entities are open maps, but at the file boundary (and for cross-language
//! conformance) these string keys are the contract. Std-only: just constants.

/// Cell reference entity: `{ "notebook": "…​.ipynb", "cell": "id" | index }`.
pub const REF_NOTEBOOK: &str = "notebook";
pub const REF_CELL: &str = "cell";

/// Resolved-cell entity keys (normalized nbformat cell fields).
pub const CELL_TYPE: &str = "cell_type";
pub const CELL_ID: &str = "id";
pub const CELL_SOURCE: &str = "source";
pub const CELL_METADATA: &str = "metadata";
pub const CELL_OUTPUTS: &str = "outputs";
pub const CELL_EXECUTION_COUNT: &str = "execution_count";

/// The `metadata.dynrt` namespace for dyn-rt configuration.
pub const DYNRT_METADATA: &str = "dynrt";

/// Reserved mime key in an output's `data` bundle that carries a directive
/// (`{kind:"invoke", notebook, cell, args, strategy}`).
pub const DIRECTIVE_MIME: &str = "application/vnd.dynrt.directive+json";
