//! Adapter-layer suites for jsonpath-notebook (ADR 0009), organized by the port
//! each adapter file implements: `contents/` (the `ComposedPathContentsService`
//! adapter, incl. its core `ContentsService` impl).

pub mod contents;
