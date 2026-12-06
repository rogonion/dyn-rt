//! dyn-rt comrak-markdown module: markdown as a **mutable tree AST** — the
//! domain is comrak's (`AstNode` arena tree + `NodeValue`; deliberate ADR 0002
//! exception, user-authorized; comrak is BSD-2-Clause), with our ports on top:
//! [`domain::MarkdownParser`] (parse / render / streaming render) and
//! [`domain::PostProcessor`] — the hook loop [`application::parse_with`]
//! runs over the parsed tree so callers can read and expand the AST in place.
//!
//! General-purpose: the module knows nothing about dyn-rt directives or
//! notebooks; interpretation belongs to consumers (e.g. the jupyter-server
//! runtime, where code cells are markdown carrying directives).
//!
//! Layers per ADR 0007: `domain.rs` (AST re-export + ports), `application.rs`
//! (use cases), `adapters/comrak.rs` (the parser port), `error.rs`
//! ([`MarkdownError`]).

pub mod adapters;
pub mod application;
pub mod domain;
pub mod error;

pub use application::*;
pub use domain::*;
pub use error::MarkdownError;
