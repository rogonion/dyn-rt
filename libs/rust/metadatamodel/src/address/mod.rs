//! `address` subdomain: node ids (`<depth>.<key>`, e.g. `2.Bio`) as the short
//! unique identification of a field/group — the mandatory `group:depth`
//! combined with the key unique within the parent — plus find/walk use cases
//! (find by id, linear dive, parent/children/next/prev cursor moves) for
//! walking a metadata model tree relative to a cursor position.

pub mod application;
pub mod domain;

pub use application::*;
pub use domain::*;
