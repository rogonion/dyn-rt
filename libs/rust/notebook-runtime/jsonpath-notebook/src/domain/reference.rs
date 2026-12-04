//! The reference VOCABULARY (shared, role-less): a **source reference** is an
//! open `EntityMap` that a [`SourceService`](dyn_rt_notebook_runtime::domain::SourceService)
//! resolves into a cell. Standard keys (re-exported from notebook-runtime's
//! key registry): `scheme` (how to resolve), scheme-specific props (`fn`,
//! `args`, `cell`, `uri`, …), and the OPTIONAL ordered routing hints `sources`
//! / `kernels` (arrays of port `id()`s) which the default runtime
//! (`ComposedNotebookRuntime`) routes on and which are stamped into the cell
//! (`metadata.dynrt.sources`/`kernels`) so they track all the way to
//! `execute`.

use dyn_rt_notebook_runtime::adapters::keys::{REF_KERNELS, REF_SCHEME, REF_SOURCES};

pub use dyn_rt_notebook_runtime::adapters::keys::{SCHEME_CELL, SCHEME_FN};

/// The scheme key of a reference (re-exported for one-import convenience).
pub const REFERENCE_SCHEME: &str = REF_SCHEME;
/// Ordered source-id hint key of a reference.
pub const REFERENCE_SOURCES: &str = REF_SOURCES;
/// Ordered kernel-id hint key of a reference.
pub const REFERENCE_KERNELS: &str = REF_KERNELS;
