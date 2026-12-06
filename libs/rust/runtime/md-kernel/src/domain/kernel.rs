//! md kernel domain, kernel subdomain (ADR 0018): the dyn-rt directive model
//! and the [`DirectiveHandler`] port.
//!
//! A code cell is markdown. Fenced blocks tagged in their info string carry
//! directives — the kernel configuration is the first fenced block tagged
//! ```` ```toml dynrt.md-kernel.config ```` (first-come-first-serve);
//! `<!--dynrt-directive-->` / `<!--dynrt-kernel-request-->` HTML comments are
//! optional annotations. Every other fenced block tagged
//! ```` ```<format> dynrt.<key> ```` (or the url-like ```` ```<format>?dynrt=<key> ````)
//! is a backend instruction directive. The md kernel parses ONLY the
//! kernel-request configuration and routes; the backend handler receives the
//! parsed AST itself and interprets the rest.

use dyn_rt_comrak_markdown::domain::AstNode;
use dyn_rt_jupyter_protocol::domain::ExecuteRequest;
use dyn_rt_jupyter_server::domain::server::ExecutionContext;
use dyn_rt_reflect::EntityMap;

use crate::error::MdKernelError;

/// The optional HTML comment annotation marking the directive envelope:
/// `<!--dynrt-directive-->`. Purely cosmetic — the info-string tags on fenced
/// blocks are the true determiners.
pub const DIRECTIVE_ENVELOPE_MARKER: &str = "dynrt-directive";

/// The optional HTML comment annotation marking the kernel-request section
/// (the part the md kernel itself processes): `<!--dynrt-kernel-request-->`.
pub const KERNEL_REQUEST_MARKER: &str = "dynrt-kernel-request";

/// The directive key of the kernel-configuration fenced block inside the
/// kernel-request section, e.g. ```` ```toml dynrt.md-kernel.config ````.
pub const KERNEL_CONFIG_KEY: &str = "md-kernel.config";

/// The `dynrt.` marker in a fenced block's info string (`toml dynrt.<key>`).
pub const DIRECTIVE_INFO_PREFIX: &str = "dynrt.";

/// The url-like in-line marker variant (`toml?dynrt=<key>`).
pub const DIRECTIVE_INFO_QUERY: &str = "dynrt=";

/// One extracted instruction directive, in document order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Directive {
    /// The full directive key after the `dynrt.` / `dynrt=` marker,
    /// e.g. `rust-fn-kernel.invoke`.
    pub key: String,
    /// The fenced block's format token (`toml` / `json` / `yaml` / …).
    pub format: String,
    /// The fenced block's literal (the payload).
    pub value: String,
}

/// The parsed kernel request: which registered handler should run the cell.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct KernelRequest {
    /// The exact registry name (`name = "rust-fn"` in the config).
    pub name: Option<String>,
    /// Tags, in declared order (order = importance for matching).
    pub tags: Vec<String>,
    /// Capabilities, in declared order (order = importance for matching).
    pub capabilities: Vec<String>,
    /// The config snippet's format token.
    pub format: String,
    /// The raw config snippet text.
    pub raw: String,
}

/// Everything the md kernel extracts from one code cell: the kernel request
/// (if the cell declares one) plus the instruction directives forwarded to
/// the routed handler.
#[derive(Debug, Default, Clone)]
pub struct CellDirectives {
    /// The kernel request from the `<!--dynrt-kernel-request-->` section, if any.
    pub kernel_request: Option<KernelRequest>,
    /// Instruction directives, in document order.
    pub instructions: Vec<Directive>,
}

/// One streamed output line-group a handler produces (`stream` iopub message).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StreamOutput {
    /// The stream name (`stdout` / `stderr`).
    pub name: String,
    /// The stream text.
    pub text: String,
}

/// An in-band error a handler reports (`error` iopub message).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HandlerError {
    /// The error name (like an exception class).
    pub ename: String,
    /// The error value (message).
    pub evalue: String,
    /// The traceback lines.
    pub traceback: Vec<String>,
}

/// What a [`DirectiveHandler`] returns for one cell: streams, an optional
/// `execute_result` payload, or an error — the md kernel wraps these into
/// the protocol broadcasts.
#[derive(Debug, Default)]
pub struct HandlerOutcome {
    /// Stream outputs, in order.
    pub streams: Vec<StreamOutput>,
    /// An `execute_result` payload (`data` of the reply), if any.
    pub result: Option<EntityMap>,
    /// An in-band error, if the handler failed.
    pub error: Option<HandlerError>,
}

impl HandlerOutcome {
    /// An outcome with only stream outputs.
    pub fn streams(streams: Vec<StreamOutput>) -> Self {
        HandlerOutcome {
            streams,
            result: None,
            error: None,
        }
    }

    /// An outcome with a stream and an `execute_result` payload.
    pub fn result(streams: Vec<StreamOutput>, result: EntityMap) -> Self {
        HandlerOutcome {
            streams,
            result: Some(result),
            error: None,
        }
    }

    /// An error outcome.
    pub fn error(error: HandlerError) -> Self {
        HandlerOutcome {
            streams: Vec::new(),
            result: None,
            error: Some(error),
        }
    }
}

/// PORT: one dyn-rt capability the md kernel routes to, selected by the cell's
/// kernel-request configuration (exact `name`, else `tags` / `capabilities`
/// intersection in declared order). The handler receives the parsed markdown
/// **AST root** (backend instruction blocks live in it — the md kernel never
/// interprets them), the directive map (the parsed `kernel` config tree plus
/// every instruction directive's raw payload under its full key), the parsed
/// execute request (code + cell_id + flags), and the execution context.
pub trait DirectiveHandler {
    /// The handler name — matched against the kernel request's `name`.
    fn name(&self) -> &str;

    /// Tags this handler answers to (for tag-based routing when no exact
    /// name matches).
    fn tags(&self) -> Vec<String> {
        Vec::new()
    }

    /// Capabilities this handler offers (for capability-based routing).
    fn capabilities(&self) -> Vec<String> {
        Vec::new()
    }

    /// Processes one cell. `ast` is the parsed markdown AST root of the code
    /// string; `directives` is the cell's directive map (see
    /// [`crate::application::kernel::directives_map`]).
    fn handle<'a>(
        &mut self,
        ast: &'a AstNode<'a>,
        directives: &EntityMap,
        request: &ExecuteRequest,
        ctx: &ExecutionContext,
    ) -> Result<HandlerOutcome, MdKernelError>;
}
