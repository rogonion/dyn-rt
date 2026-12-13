//! dyn-rt-validator — validate a document through the dyn-rt runtime (ADR 0024).
//!
//! A [`Validator`](domain::Validator) is a program, not a kernel: it drives a
//! [`dyn-rt-stack`] Stack's jupyter client. `validate(doc, config)`:
//!
//! 1. executes a `manipulation.doc.set` cell (the source document enters the
//!    fn-kernel session ctx),
//! 2. walks the document's paths ([`application::walk_paths`]; root /
//!    explicit paths / leaves-only configurable),
//! 3. for each path resolves a rule in the stack's key-router registry —
//!    jsonpath rule first, then a `type`-key (typeid) rule when
//!    [`WalkConfig::use_type_rules`] is on — skipping paths with no rule,
//! 4. executes one cell (`ctx/set current_path` + the key-router lookup), which
//!    routes dynrt → key-router → injected invoke → fn-kernel, running the
//!    validator fn,
//! 5. parses the wire verdict (a bool `execute_result`, or an error
//!    broadcast) into a [`ValidationReport`](domain::ValidationReport).
//!
//! The crate ships default validator fns
//! ([`application::register_default_validators`]): `validator.type` (the value
//! at the current path has the expected type key) and `validator.present` (the
//! path exists) — ordinary registry entries, overridable like any fn.
//!
//! ```rust
//! use dyn_rt_validator::domain::{Validator, WalkConfig};
//! use dyn_rt_validator::adapters::stack::DefaultValidator;
//!
//! let validator = DefaultValidator::with_default_stack();
//! // validator.validate(&doc, &WalkConfig::default()) — see README for a full run
//! let _ = validator;
//! ```

pub mod adapters;
pub mod application;
pub mod domain;
pub mod error;

pub use application::register_default_validators;
pub use domain::{
    CURRENT_PATH_CTX_KEY, Source, ValidationReport, Validator, Violation, WalkConfig,
};
pub use error::ValidatorError;
