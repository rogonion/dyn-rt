//! super-kernel domain, kernel subdomain (ADR 0018): the dyn-rt directive
//! model and the [`DirectiveHandler`] port. A code cell is markdown; dyn-rt
//! directives ride in it as HTML comments (`<!-- dynrt:key value -->`) or
//! fenced blocks (```` ```dynrt.key ```` with the block literal as value).
//! Extraction turns them into an ordered [`Directive`] list / an `EntityMap`.

use dyn_rt_jupyter_protocol::domain::ExecuteRequest;
use dyn_rt_jupyter_server::domain::server::ExecutionContext;
use dyn_rt_reflect::EntityMap;

use crate::error::SuperKernelError;

/// The prefix marking an HTML comment as a dyn-rt directive: `dynrt:key value`.
pub const DIRECTIVE_PREFIX: &str = "dynrt:";

/// The fenced-code-block info-string prefix marking a dyn-rt directive block:
/// ` ```dynrt.key ` — the block's literal is the directive value.
pub const DIRECTIVE_INFO_PREFIX: &str = "dynrt.";

/// The directive key selecting which handler executes the cell.
pub const KERNEL_DIRECTIVE: &str = "kernel";

/// One extracted dyn-rt directive, in document order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Directive {
    /// The directive key (without the `dynrt:` / `dynrt.` prefix), e.g. `kernel`.
    pub key: String,
    /// The directive value (rest of the comment line, or the fenced block literal).
    pub value: String,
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
/// `execute_result` payload, or an error — the super-kernel wraps these into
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

/// PORT: one dyn-rt capability the super-kernel dispatches to, selected by the
/// cell's `dynrt:kernel` directive value (e.g. `rust-fn`, `jsonpath`). The
/// handler receives the extracted directives plus the parsed execute request
/// (code + cell_id + flags) and returns a [`HandlerOutcome`].
pub trait DirectiveHandler {
    /// The handler name — matched against the `dynrt:kernel` directive value.
    fn name(&self) -> &str;

    /// Processes one cell. `directives` is the cell's directive map
    /// (last-wins per key; see
    /// [`crate::application::kernel::directives_map`]).
    fn handle(
        &mut self,
        directives: &EntityMap,
        request: &ExecuteRequest,
        ctx: &ExecutionContext,
    ) -> Result<HandlerOutcome, SuperKernelError>;
}
