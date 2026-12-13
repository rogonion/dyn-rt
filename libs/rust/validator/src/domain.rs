//! dyn-rt-validator domain: the [`Validator`] port and the report/config shapes.

use dyn_rt_reflect::Reflect;

use crate::error::ValidatorError;

/// The ctx key under which the driver stores the path currently being
/// validated, so validator fns can read it from the shared `FnContext`.
pub const CURRENT_PATH_CTX_KEY: &str = "validator.current_path";

/// How the document under validation is sourced — it does not have to cross
/// the wire as a literal.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum Source {
    /// The doc crosses as a JSON payload in a literal `manipulation.doc.set`
    /// value (default).
    #[default]
    Wire,
    /// `doc.set`'s value is `type = "invocation"` of the registered fn `name` —
    /// the native value that fn returns becomes the document (never
    /// stringified).
    Fn(String),
    /// `doc.set`'s value is an invocation of the default `validator.ctx_source`
    /// fn with `key` — the value the program stored under `key` in the shared
    /// `FnContext` (see `Stack::fn_context`) becomes the document.
    CtxKey(String),
}

/// How the walk enumerates the paths to validate.
#[derive(Debug, Clone)]
pub struct WalkConfig {
    /// Start the walk at this jsonpath instead of the document root `$`.
    pub root: Option<String>,
    /// Validate exactly these paths instead of walking the document.
    pub paths: Option<Vec<String>>,
    /// Only validate leaf (scalar) paths — default true.
    pub leaves_only: bool,
    /// Fall back to `type`-processor (typeid) rules when no jsonpath rule
    /// matches a path — default true.
    pub use_type_rules: bool,
    /// Where the document comes from — default `Source::Wire`.
    pub source: Source,
}

impl Default for WalkConfig {
    /// Walk the whole document, leaves only, with type-rule fallback, doc over
    /// the wire.
    fn default() -> Self {
        WalkConfig {
            root: None,
            paths: None,
            leaves_only: true,
            use_type_rules: true,
            source: Source::Wire,
        }
    }
}

impl WalkConfig {
    /// Walk the whole document, leaves only, with type-rule fallback.
    pub fn whole_document() -> Self {
        WalkConfig::default()
    }
}

/// One validation failure: the path and why it failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Violation {
    pub path: String,
    pub message: String,
}

/// The outcome of one `validate` run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValidationReport {
    /// True when no violations were found.
    pub valid: bool,
    /// How many paths had a rule and were executed.
    pub checked: usize,
    pub violations: Vec<Violation>,
}

/// PORT: what it means to BE a validator — validate `doc` under `config` and
/// report. The default adapter is [`crate::adapters::stack::DefaultValidator`],
/// which drives a dyn-rt stack's client; any other driver (e.g. a remote one)
/// implements the same port.
pub trait Validator {
    fn validate(
        &self,
        doc: &dyn Reflect,
        config: &WalkConfig,
    ) -> Result<ValidationReport, ValidatorError>;
}
