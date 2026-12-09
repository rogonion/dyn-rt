//! Shared helpers for the rust-fn-kernel test suites (ADR 0009): a sample
//! FnRegistry, fixture loaders, and message-content readers.

// FnRegistry is not Send/Sync (Reflect values are not Send) — fine for tests.
#![allow(clippy::arc_with_non_send_sync)]

use std::sync::Arc;

use dyn_rt_jupyter_protocol::application::new_header;
use dyn_rt_jupyter_protocol::domain::{Channel, Envelope, Message, msg};
use dyn_rt_reflect::{EntityMap, Reflect, box_reflect, entity_map};
use dyn_rt_rust_fn_kernel_old::application::kernel::FnRegistry;
use dyn_rt_rust_fn_kernel_old::error::RustFnError;

/// Reads a shared rust-fn-kernel fixture from `libs/testdata/rust-fn-kernel/`
/// (ADR 0004 tier 2).
pub fn fixture(name: &str) -> String {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../testdata/rust-fn-kernel/"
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

/// A sample registry: add(a,b), greet(name), shout(text), explode().
pub fn sample_registry() -> Arc<FnRegistry> {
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
    registry.register("explode", |_args: &EntityMap| {
        Err(RustFnError::FnFailed {
            name: "explode".to_string(),
            message: "boom".to_string(),
        })
    });
    registry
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
    use dyn_rt_jupyter_protocol::domain::exec;
    request_of(
        msg::EXECUTE_REQUEST,
        entity_map! {
            exec::CODE => code.to_string(),
            exec::CELL_ID => cell_id.to_string(),
            exec::SILENT => silent,
            exec::STORE_HISTORY => true,
            exec::USER_EXPRESSIONS => EntityMap::new(),
            exec::ALLOW_STDIN => true,
            exec::STOP_ON_ERROR => true,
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
