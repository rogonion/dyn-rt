//! dyn-rt — the dynamic runtime library (Rust port).
//!
//! dyn-rt is a dynamic layer over a language's own data types (built-ins and
//! user-defined structs/classes), explored and manipulated at any tree depth
//! via JSONPath-style paths, reflection, and schemas. There is no built-in
//! JSON value model: JSON values are `serde_json::Value` through reflect's
//! `serde-json` adapter (feature `serde-json`), and dynamic maps are
//! `EntityMap` (ADR 0016 overrules ADR 0010).
//!
//! One crate, one module per context/feature so dependents only build what
//! they use (ADR 0003). Module layout per ADR 0007:
//!
//! - `path` (feature `jsonpath`, in default): JSONPath parsing/resolution over
//!   any reflected tree.
//! - `schema` (feature `schema`, in default): schemas over reflected data.
//! - `manipulation` (feature `manipulation`, in default): `DynObject` +
//!   get/set/delete/for_each at a JSONPath.
//! - `reflect` (feature `reflect`, in default): general-purpose runtime
//!   reflection — usable independently of the rest.
//! - `metadatamodel`: metadata model on top of the dynamic layer.
//! - `notebook-runtime` (feature `notebook-runtime`, opt-in): the execution
//!   runtime for nbformat notebooks — the `NotebookRuntime` provider port
//!   over `SourceService` / `KernelDispatcher` / `NotebookCellExecutor` plus
//!   adapters (`FnBackend`, `NotebookFileStoreSource`, testkit,
//!   `DynRtNotebookRuntime`); `notebook-runtime-file-store` adds the
//!   `.ipynb` source + official nbformat v4 schema validation (ADR 0011).

#[cfg(feature = "reflect")]
pub mod reflect {
    //! General-purpose runtime reflection (the go-`reflect` analogue).
    pub use dyn_rt_reflect::*;
}

#[cfg(feature = "jsonpath")]
pub mod jsonpath {
    //! JSONPath over any reflected tree: AST (domain), parse use cases
    //! (application), regex tokenizer (adapters).
    pub use dyn_rt_jsonpath::adapters::{JsonPathRegistry, RegexPathTokenizer, TrieLineageIndex};
    pub use dyn_rt_jsonpath::application::{parse::*, registry::*};
    pub use dyn_rt_jsonpath::domain::*;
    // AST constructor macros (for writing path tables, e.g. in tests)
    pub use dyn_rt_jsonpath::{
        json_path_index_selector_segment, json_path_key_selector_segment, json_path_root_segment,
        json_path_slice_selector_segment, json_path_union_selector_segment,
        json_path_wildcard_segment, new_recursive_descent_segment, new_recursive_descent_segments,
    };

    /// Parse a JSONPath string into its deconstructed AST, using the
    /// default regex tokenizer.
    ///
    /// Example: `$.store.book[0].title`
    pub fn parse(path: &str) -> RecursiveDescentSegments {
        parse_path(&RegexPathTokenizer, path)
    }
}

#[cfg(feature = "schema")]
pub mod schema {
    //! The schema module (ADR 0014): converter/validator registries keyed by
    //! JSONPath (ports over jsonpath-notebook), a schema runtime that executes
    //! them (`validate_at`/`convert_at`), the default TypeInfo converter/
    //! validator + tree walks (application), and the dynrt_runtime + deser
    //! adapters.
    #[cfg(feature = "deser")]
    pub use dyn_rt_schema::adapters::deser;
    pub use dyn_rt_schema::adapters::runtime::dynrt_runtime::{
        DynRtSchemaProvider, DynRtSchemaRuntime,
    };
    pub use dyn_rt_schema::application::*;
    pub use dyn_rt_schema::domain::*;
}

#[cfg(feature = "manipulation")]
pub mod manipulation {
    //! Dynamic manipulation of reflected data: `DynObject` (the entrypoint
    //! wrapper) plus get / set / delete / for_each at a JSONPath (domain
    //! cursor, application use cases, string-path adapters).
    pub use dyn_rt_manipulation::adapters::*;
    pub use dyn_rt_manipulation::application::*;
    pub use dyn_rt_manipulation::domain::*;
    pub use dyn_rt_manipulation::error::ManipulationError;
}

#[cfg(feature = "metadatamodel")]
pub mod metadatamodel {
    //! Metadata model on top of the dynamic layer: one submodule per
    //! subdomain (core, address, fieldcolumns, database, filter, iter,
    //! flattener, unflattener, groupindex, rows), each with
    //! domain/application/adapters.
    pub use dyn_rt_metadatamodel::address;
    pub use dyn_rt_metadatamodel::core;
    pub use dyn_rt_metadatamodel::database;
    pub use dyn_rt_metadatamodel::error::MetadatamodelError;
    pub use dyn_rt_metadatamodel::fieldcolumns;
    pub use dyn_rt_metadatamodel::filter;
    pub use dyn_rt_metadatamodel::flattener;
    pub use dyn_rt_metadatamodel::groupindex;
    pub use dyn_rt_metadatamodel::iter;
    pub use dyn_rt_metadatamodel::rows;
    pub use dyn_rt_metadatamodel::unflattener;
}

#[cfg(feature = "notebook-runtime")]
pub mod notebook_runtime {
    //! The notebook-runtime module (ADR 0011): the execution runtime for
    //! nbformat notebooks over the dynamic layer. Domain ports (`SourceService`
    //! and `ContentsService` on the retrieval side, `Kernel` and
    //! `KernelDispatcher` on the execution side, `Context`,
    //! `NotebookCellExecutor`, and the `NotebookRuntime` provider port with
    //! registry-like `register_*` methods) plus adapters organized by port:
    //! `sources/` (incl. the default searchable `SourceRegistry` and
    //! `CellRefSource`), `contents/` (the default `ContentsRegistry` /
    //! `ProxyContents`), `dispatchers/` (the default `KernelRegistry`),
    //! `contexts/`, `runtimes/` (the one default runtime `DynRtNotebookRuntime`
    //! composing the three registries, plus the testkit), `sinks/` (streaming).
    pub use dyn_rt_notebook_runtime::*;
}

#[cfg(feature = "rust-fn")]
pub mod rust_fn {
    //! The rust-fn backend crate (ADR 0011 amendment 12): the in-program Rust
    //! fn execution — ONLY a `SourceService` (`FnSource`, owns the fn registry;
    //! resolves fn references to cells carrying the function pointer; also a
    //! `ContentsService` over the slug registry) and a leaf `Kernel`
    //! (`FnKernel`, executes the pointer) — everything else is the default.
    //! The `FnBackend` bundle registers them into the shared default
    //! `DynRtNotebookRuntime`.
    pub use dyn_rt_rust_fn::*;
}

#[cfg(feature = "jsonpath-notebook")]
pub mod jsonpath_notebook {
    //! The jsonpath-notebook module (ADR 0013): the JSONPath-keyed
    //! `ContentsService` — a `PathRegistry<EntityMap>` of references
    //! (`{scheme, …props, sources?, contents?, kernels?}`) curated by the
    //! `PathContentsService` port (default `references_at`/`reference_at`/
    //! `cell_at`/`run_at` use cases + an explicit default slot) and the
    //! `JsonPathContentsService` adapter. It provides NO source/kernel of
    //! its own: `new(source, kernel)` takes any ports and uses the default
    //! `DynRtNotebookRuntime` for routing and execution.
    pub use dyn_rt_jsonpath_notebook::*;
}
