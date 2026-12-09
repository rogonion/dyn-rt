//! Shared helpers for the reference-router-kernel test suites (ADR 0009): a
//! sample ReferenceRegistry (jsonpath provider with three references), a stub
//! KernelRouter, fixture loaders, and message-content readers.

// Reflect values are not Send/Sync, so the router Arc is not either — fine for
// the single-threaded in-process server and tests.
#![allow(clippy::arc_with_non_send_sync)]
// helpers are shared by both test binaries; each binary uses a subset
#![allow(dead_code)]

use std::sync::{Arc, Mutex};

use dyn_rt_jsonpath_reference_provider::adapters::jsonpath_provider::JsonPathReferenceIndex;
use dyn_rt_jupyter_protocol::application::{new_header, reply_envelope};
use dyn_rt_jupyter_protocol::domain::{Channel, Envelope, Message, exec, msg};
use dyn_rt_jupyter_server::domain::server::{
    ExecutionContext, KernelBackend, KernelReply, KernelSpec,
};
use dyn_rt_jupyter_server::error::ServerError;
use dyn_rt_md_router_kernel_old::domain::kernel::KernelRouter;
use dyn_rt_reference_router_kernel::application::kernel::ReferenceRegistry;
use dyn_rt_reference_router_kernel::domain::kernel::Reference;
use dyn_rt_reflect::{EntityMap, Reflect, box_reflect, entity_map};
use dyn_rt_rust_fn_kernel_old::application::kernel::{FnRegistry, RustFnKernel};
use dyn_rt_rust_fn_kernel_old::error::RustFnError;

/// A rust-fn invoke snippet stored as the inline `code` of the `$.refs.add`
/// reference.
pub const INVOKE_ADD_CODE: &str = "```toml dynrt.rust-fn-kernel.invoke\nfn_name = \"add\"\n\n[arguments.a]\ntype = \"value\"\nvalue = 2\n\n[arguments.b]\ntype = \"value\"\nvalue = 3\n```\n";

/// The `$.refs.greet` reference's inline code.
pub const INVOKE_GREET_CODE: &str = "```toml dynrt.rust-fn-kernel.invoke\nfn_name = \"greet\"\n\n[arguments.name]\ntype = \"value\"\nvalue = \"ada\"\n```\n";

/// The `$.refs.shout` reference's inline code (registered after the fact in
/// the adapter tests).
pub const INVOKE_SHOUT_CODE: &str = "```toml dynrt.rust-fn-kernel.invoke\nfn_name = \"shout\"\n\n[arguments.text]\ntype = \"value\"\nvalue = \"hi\"\n```\n";

/// Reads a shared reference-router-kernel fixture from
/// `libs/testdata/reference-router-kernel/` (ADR 0004 tier 2).
pub fn fixture(name: &str) -> String {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../testdata/reference-router-kernel/"
    );
    std::fs::read_to_string(format!("{path}{name}")).expect("testdata file")
}

/// Loads an `.ipynb` fixture and returns its first code cell as
/// `(cell_id, source)`.
pub fn code_cell_of(fixture_name: &str) -> (String, String) {
    use dyn_rt_jupyter_protocol::adapters::nbformat::serde_json::SerdeJsonNotebookCodec;
    use dyn_rt_jupyter_protocol::domain::NotebookCodec;
    use dyn_rt_jupyter_protocol::domain::nb;
    use dyn_rt_reflect::as_sequence;

    let codec = SerdeJsonNotebookCodec;
    let notebook = codec
        .from_json(&fixture(fixture_name))
        .expect("valid ipynb");
    for cell in notebook.cells().expect("cells") {
        if cell.get_str(nb::CELL_TYPE) != Some(nb::CODE) {
            continue;
        }
        let id = cell.get_str(nb::CELL_ID).unwrap_or_default().to_string();
        let source_value = cell.get(nb::SOURCE).expect("source");
        let source = match source_value.reflect_scalar_string() {
            Some(text) => text,
            None => as_sequence(source_value)
                .expect("source sequence")
                .reflect_iter()
                .filter_map(|line| line.reflect_scalar_string())
                .collect(),
        };
        return (id, source);
    }
    panic!("fixture {fixture_name} has no code cell");
}

/// A sample fn registry for the downstream rust-fn kernel: add / greet /
/// shout.
pub fn fn_registry() -> Arc<FnRegistry> {
    let registry = Arc::new(FnRegistry::new());
    registry.register("add", |args: &EntityMap| {
        let a = args.get_i64("a").ok_or_else(|| RustFnError::ArgError {
            message: "missing a".to_string(),
        })?;
        let b = args.get_i64("b").ok_or_else(|| RustFnError::ArgError {
            message: "missing b".to_string(),
        })?;
        Ok(box_reflect(a + b))
    });
    registry.register("greet", |args: &EntityMap| {
        let name = args.get_str("name").unwrap_or("world");
        Ok(box_reflect(format!("hello {name}")))
    });
    registry.register("shout", |args: &EntityMap| {
        let text = args.get_str("text").unwrap_or("");
        Ok(box_reflect(format!("{}!", text.to_uppercase())))
    });
    registry
}

/// A sample ReferenceRegistry: one jsonpath provider with three references —
/// `$.refs.add` / `$.refs.greet` (form A: inline code), `$.refs.libadd`
/// (form B: notebook+cell_id). Returns the registry and the index handle so
/// tests can register more references after the fact.
pub fn sample_registry() -> (Arc<ReferenceRegistry>, Arc<JsonPathReferenceIndex>) {
    let index = Arc::new(JsonPathReferenceIndex::new());
    index
        .register(
            "$.refs.add",
            Reference {
                kernel: Some("rust-fn".to_string()),
                code: Some(INVOKE_ADD_CODE.to_string()),
                ..Default::default()
            },
        )
        .expect("register add");
    index
        .register(
            "$.refs.greet",
            Reference {
                kernel: Some("rust-fn".to_string()),
                code: Some(INVOKE_GREET_CODE.to_string()),
                ..Default::default()
            },
        )
        .expect("register greet");
    index
        .register(
            "$.refs.libadd",
            Reference {
                kernel: Some("rust-fn".to_string()),
                notebook: Some("lib.ipynb".to_string()),
                cell_id: Some("cell-invoke-add".to_string()),
                ..Default::default()
            },
        )
        .expect("register libadd");
    let registry = Arc::new(ReferenceRegistry::new());
    registry.register_provider(index.clone());
    (registry, index)
}

/// One recorded route: (kernel name, code, silent, store_history, allow_stdin,
/// stop_on_error).
pub type RoutedRecord = (String, String, bool, bool, bool, bool);

/// A stub [`KernelRouter`]: records every routed message's execution flags and
/// either delegates to a real backend (e.g. a `RustFnKernel`) or returns a
/// canned ok reply.
pub struct StubRouter {
    pub routed: Mutex<Vec<RoutedRecord>>,
    backend: Mutex<Option<Box<dyn KernelBackend>>>,
}

impl StubRouter {
    pub fn new() -> Self {
        StubRouter {
            routed: Mutex::new(Vec::new()),
            backend: Mutex::new(None),
        }
    }

    pub fn with_backend(backend: Box<dyn KernelBackend>) -> Self {
        StubRouter {
            routed: Mutex::new(Vec::new()),
            backend: Mutex::new(Some(backend)),
        }
    }

    /// A stub router whose backend is a rust-fn kernel over `registry`.
    pub fn rust_fn(registry: Arc<FnRegistry>) -> Self {
        StubRouter::with_backend(Box::new(RustFnKernel::new(Some(registry))))
    }

    pub fn routed_names(&self) -> Vec<String> {
        self.routed
            .lock()
            .expect("routed lock")
            .iter()
            .map(|r| r.0.clone())
            .collect()
    }
}

impl KernelRouter for StubRouter {
    fn list_specs(&self) -> Result<Vec<KernelSpec>, ServerError> {
        Ok(vec![
            dyn_rt_reference_router_kernel::adapters::kernel::ReferenceRouterProvisioner::spec(),
        ])
    }

    fn route(
        &self,
        kernel_name: &str,
        message: Message,
        ctx: &ExecutionContext,
    ) -> Result<KernelReply, ServerError> {
        let content = message
            .envelope
            .content
            .reflect_as_any()
            .downcast_ref::<EntityMap>()
            .expect("content map");
        let record: RoutedRecord = (
            kernel_name.to_string(),
            content.get_str(exec::CODE).unwrap_or("").to_string(),
            content
                .get(exec::SILENT)
                .and_then(|v| v.reflect_scalar_bool())
                .unwrap_or(false),
            content
                .get(exec::STORE_HISTORY)
                .and_then(|v| v.reflect_scalar_bool())
                .unwrap_or(false),
            content
                .get(exec::ALLOW_STDIN)
                .and_then(|v| v.reflect_scalar_bool())
                .unwrap_or(false),
            content
                .get(exec::STOP_ON_ERROR)
                .and_then(|v| v.reflect_scalar_bool())
                .unwrap_or(false),
        );
        self.routed.lock().expect("routed lock").push(record);
        let mut guard = self.backend.lock().expect("backend lock");
        if let Some(backend) = guard.as_mut() {
            return backend.handle(&message, ctx);
        }
        Ok(KernelReply {
            reply: Some(Message {
                envelope: reply_envelope(
                    &message.envelope,
                    msg::EXECUTE_REPLY,
                    box_reflect(entity_map! {
                        "status" => "ok".to_string(),
                        "execution_count" => 1i64,
                        "user_expressions" => EntityMap::new(),
                    }),
                ),
                channel: Channel::Shell,
            }),
            broadcasts: Vec::new(),
        })
    }
}

/// Builds a shell request message of `msg_type` with an EntityMap content.
#[allow(dead_code)]
pub fn request_of(msg_type: &str, content: EntityMap) -> Message {
    Message {
        envelope: Envelope {
            header: new_header(msg_type, "test-session", "tester"),
            parent_header: None,
            metadata: EntityMap::new(),
            content: box_reflect(content),
            buffers: Vec::new(),
        },
        channel: Channel::Shell,
    }
}

/// Builds a shell `execute_request` with explicit flags.
#[allow(dead_code)]
pub fn execute_request_flags(code: &str, cell_id: &str, silent: bool) -> Message {
    execute_request_full(code, cell_id, silent, true, true, true)
}

/// Builds a shell `execute_request` with every flag explicit.
#[allow(dead_code)]
pub fn execute_request_full(
    code: &str,
    cell_id: &str,
    silent: bool,
    store_history: bool,
    allow_stdin: bool,
    stop_on_error: bool,
) -> Message {
    request_of(
        msg::EXECUTE_REQUEST,
        entity_map! {
            exec::CODE => code.to_string(),
            exec::CELL_ID => cell_id.to_string(),
            exec::SILENT => silent,
            exec::STORE_HISTORY => store_history,
            exec::USER_EXPRESSIONS => EntityMap::new(),
            exec::ALLOW_STDIN => allow_stdin,
            exec::STOP_ON_ERROR => stop_on_error,
        },
    )
}

/// Reads a message content map field as a string, for assertions.
#[allow(dead_code)]
pub fn content_str(message: &Message, key: &str) -> String {
    message
        .envelope
        .content
        .reflect_as_any()
        .downcast_ref::<EntityMap>()
        .and_then(|content| content.get_str(key))
        .unwrap_or("<missing>")
        .to_string()
}

/// Reads a message content map i64 field as a string, for assertions.
#[allow(dead_code)]
pub fn content_i64(message: &Message, key: &str) -> String {
    message
        .envelope
        .content
        .reflect_as_any()
        .downcast_ref::<EntityMap>()
        .and_then(|content| content.get(key))
        .and_then(|value| value.reflect_scalar_i64())
        .map(|n| n.to_string())
        .unwrap_or_else(|| "<missing>".to_string())
}

/// Renders a message as `channel:msg_type` for assertions.
#[allow(dead_code)]
pub fn kind_of(message: &Message) -> String {
    format!(
        "{}:{}",
        message.channel.as_str(),
        message.envelope.header.msg_type
    )
}
