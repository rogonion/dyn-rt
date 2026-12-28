#![allow(dead_code)] // shared helpers: not every suite uses every helper
//! Shared helpers for the dyn-rt-stack test suites (ADR 0009): shared .ipynb
//! fixture loading (libs/testdata, tier 2), an fn registry with add/double, a
//! lookup cell builder, and message-content readers.

use dyn_rt_fn_kernel::adapters::registry::DefaultFnRegistry;
use dyn_rt_fn_kernel::domain::ctx::FnContext;
use dyn_rt_fn_kernel::domain::kernel::register_fn;
use dyn_rt_reflect::{EntityMap, Reflect, as_map, box_reflect};

/// Reads a shared fn-kernel fixture from `libs/testdata/fn-kernel/` (ADR 0004
/// tier 2 — shared with other languages' ports).
pub fn fn_kernel_fixture(name: &str) -> String {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../testdata/fn-kernel/");
    std::fs::read_to_string(format!("{path}{name}")).expect("testdata file")
}

/// Loads an `.ipynb` fixture and returns its first code cell as
/// `(cell_id, source)` — `source` joins the nbformat line-array form.
pub fn code_cell_of(fixture: &str) -> (String, String) {
    code_cell_of_text(&fn_kernel_fixture(fixture), fixture)
}

/// Reads a shared manipulation-kernel fixture from
/// `libs/testdata/manipulation-kernel/` (ADR 0004 tier 2).
pub fn manip_fixture(name: &str) -> String {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../testdata/manipulation-kernel/"
    );
    std::fs::read_to_string(format!("{path}{name}")).expect("testdata file")
}

/// Loads a manipulation-kernel `.ipynb` fixture's first code cell as
/// `(cell_id, source)`.
pub fn manip_code_cell_of(fixture: &str) -> (String, String) {
    code_cell_of_text(&manip_fixture(fixture), fixture)
}

/// Shared nbformat code-cell extraction over a fixture JSON string.
pub fn code_cell_of_text(text: &str, fixture: &str) -> (String, String) {
    use dyn_rt_jupyter_protocol::adapters::nbformat::serde_json::SerdeJsonNotebookCodec;
    use dyn_rt_jupyter_protocol::domain::NotebookCodec;
    use dyn_rt_jupyter_protocol::domain::nb;
    use dyn_rt_reflect::as_sequence;

    let codec = SerdeJsonNotebookCodec;
    let notebook = codec.from_json(text).expect("valid ipynb");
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

/// An fn registry with `add` (a+b) and `double` (2*x) registered.
pub fn registry_with_basics() -> DefaultFnRegistry {
    let registry = DefaultFnRegistry::new();
    register_fn(&registry, "add", |args: &EntityMap, _ctx: &FnContext| {
        let a = args
            .get("a")
            .and_then(|v| v.reflect_scalar_i64())
            .unwrap_or(0);
        let b = args
            .get("b")
            .and_then(|v| v.reflect_scalar_i64())
            .unwrap_or(0);
        Ok(box_reflect(a + b))
    });
    register_fn(&registry, "double", |args: &EntityMap, _ctx: &FnContext| {
        let x = args
            .get("x")
            .and_then(|v| v.reflect_scalar_i64())
            .unwrap_or(0);
        Ok(box_reflect(x * 2))
    });
    registry
}

/// Builds a code cell with one toml directive tagged `uri` and `body`.
pub fn cell(uri: &str, body: &str) -> String {
    format!("```toml {uri}\n{body}\n```\n")
}

/// A key-router lookup cell with only a `key` (default hashmap processor).
pub fn lookup_cell(key_toml: &str) -> String {
    cell(
        "dynrt://key-router-kernel/lookup",
        &format!("key = {key_toml}\n"),
    )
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

/// Registers `add`/`double` on a shared registry handle.
pub fn register_basics(registry: &dyn dyn_rt_fn_kernel::domain::kernel::FnRegistry) {
    register_fn(registry, "add", |args: &EntityMap, _ctx: &FnContext| {
        let a = args
            .get("a")
            .and_then(|v| v.reflect_scalar_i64())
            .unwrap_or(0);
        let b = args
            .get("b")
            .and_then(|v| v.reflect_scalar_i64())
            .unwrap_or(0);
        Ok(box_reflect(a + b))
    });
    register_fn(registry, "double", |args: &EntityMap, _ctx: &FnContext| {
        let x = args
            .get("x")
            .and_then(|v| v.reflect_scalar_i64())
            .unwrap_or(0);
        Ok(box_reflect(x * 2))
    });
}
