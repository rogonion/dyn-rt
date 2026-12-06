//! dyn-rt markdown module: a GENERAL-PURPOSE CommonMark utility — parse
//! markdown text into our own AST ([`domain::Document`]) and render it back,
//! with streaming conversion ([`domain::MarkdownParser::stream_blocks`] /
//! `render_stream`) and a post-processor hook loop
//! ([`application::parse_with`] + [`domain::PostProcessor`]) that lets callers
//! read and expand the AST as it is parsed.
//!
//! The module knows nothing about dyn-rt directives or notebooks — it is plain
//! markdown. Layers per ADR 0002/0007: `domain.rs` (AST + ports, std-only),
//! `application.rs` (use cases), `adapters/` (the `pulldown-cmark` parser
//! adapter behind the default `pulldown-cmark` feature — the only third-party
//! import, in adapters only), `error.rs` ([`MarkdownError`]).

pub mod adapters;
pub mod application;
pub mod domain;
pub mod error;

pub use application::*;
pub use domain::*;
pub use error::MarkdownError;
