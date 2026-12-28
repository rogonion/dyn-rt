#![allow(dead_code)] // shared helpers: not every suite uses every helper
//! Shared helpers for the manipulation-kernel test suites (ADR 0009): shared
//! .ipynb fixture loading (libs/testdata/manipulation-kernel/, tier 2), a
//! registry with the manipulation fns + an `answer` fn (for invocation args),
//! a cell runner through DefaultFnKernel, and message-content readers.

use std::sync::Arc;

use dyn_rt_fn_kernel::adapters::kernel::DefaultFnKernel;
use dyn_rt_fn_kernel::adapters::registry::DefaultFnRegistry;
use dyn_rt_fn_kernel::domain::ctx::FnContext;
use dyn_rt_fn_kernel::domain::kernel::{FnRegistry, register_fn};
use dyn_rt_jupyter_protocol::application::execute_request;
use dyn_rt_jupyter_server::domain::server::{ExecutionContext, KernelBackend};
use dyn_rt_manipulation_kernel::register_manipulation;
use dyn_rt_reflect::{EntityMap, Reflect, as_map, box_reflect};

/// Reads a shared manipulation-kernel fixture from
/// `libs/testdata/manipulation-kernel/` (ADR 0004 tier 2 — shared with other
/// languages' ports).
pub fn manip_fixture(name: &str) -> String {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../testdata/manipulation-kernel/"
    );
    std::fs::read_to_string(format!("{path}{name}")).expect("testdata file")
}

/// Loads an `.ipynb` fixture and returns its first code cell as
/// `(cell_id, source)` — `source` joins the nbformat line-array form.
pub fn code_cell_of(fixture: &str) -> (String, String) {
    use dyn_rt_jupyter_protocol::adapters::nbformat::serde_json::SerdeJsonNotebookCodec;
    use dyn_rt_jupyter_protocol::domain::NotebookCodec;
    use dyn_rt_jupyter_protocol::domain::nb;
    use dyn_rt_reflect::as_sequence;

    let codec = SerdeJsonNotebookCodec;
    let notebook = codec
        .from_json(&manip_fixture(fixture))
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
    panic!("no code cell in fixture {fixture}")
}

/// A registry with the manipulation fns plus `answer` (returns 42) for
/// invocation-argument fixtures.
pub fn registry_with_manipulation() -> DefaultFnRegistry {
    let registry = DefaultFnRegistry::new();
    register_manipulation(&registry);
    register_fn(
        &registry,
        "answer",
        |_args: &EntityMap, _ctx: &FnContext| Ok(box_reflect(42i64)),
    );
    registry
}

/// Runs `code` through a fresh DefaultFnKernel sharing the manipulation
/// registry, and summarizes the outcome as `status|result texts|error`.
pub async fn run_cell(code: &str) -> String {
    use dyn_rt_jupyter_protocol::domain::msg;

    let registry: Arc<dyn FnRegistry> = Arc::new(registry_with_manipulation());
    let mut kernel = DefaultFnKernel::new(Some(registry), Some(FnContext::new()));
    let req = execute_request(code, "cell-1", "s1", "tester");
    let reply = kernel
        .handle(&req, &ExecutionContext::default())
        .await
        .unwrap();
    let status = reply_status(reply.reply.as_ref().unwrap()).unwrap_or_default();
    let results: Vec<String> = reply
        .broadcasts
        .iter()
        .filter(|m| m.envelope.header.msg_type == msg::EXECUTE_RESULT)
        .filter_map(result_text)
        .collect();
    let error = reply
        .broadcasts
        .iter()
        .filter(|m| m.envelope.header.msg_type == msg::ERROR)
        .find_map(error_text)
        .unwrap_or_default();
    format!("{status}|{}|{error}", results.join(","))
}

/// Reads the `text/plain` data of an execute_result broadcast, if present.
pub fn result_text(msg: &dyn_rt_jupyter_protocol::domain::Message) -> Option<String> {
    let content = msg
        .envelope
        .content
        .reflect_as_any()
        .downcast_ref::<EntityMap>()?;
    let data = content.get("data")?;
    let data = as_map(data)?;
    let text = data.reflect_get(&box_reflect("text/plain".to_string()))?;
    text.reflect_scalar_string()
}

/// Reads the `evalue` of an error broadcast, if present.
pub fn error_text(msg: &dyn_rt_jupyter_protocol::domain::Message) -> Option<String> {
    let content = msg
        .envelope
        .content
        .reflect_as_any()
        .downcast_ref::<EntityMap>()?;
    content.get_str("evalue").map(str::to_string)
}

/// Reads the `status` of an execute_reply.
pub fn reply_status(msg: &dyn_rt_jupyter_protocol::domain::Message) -> Option<String> {
    let content = msg
        .envelope
        .content
        .reflect_as_any()
        .downcast_ref::<EntityMap>()?;
    content.get_str("status").map(str::to_string)
}
