#![allow(dead_code)] // shared helpers: not every suite uses every helper
//! Shared helpers for the fn-kernel test suites (ADR 0009).

use dyn_rt_reflect::{EntityMap, Reflect, box_reflect};

/// Reads a shared fn-kernel fixture from `libs/testdata/fn-kernel/` (ADR 0004
/// tier 2 — shared with other languages' fn-kernel ports).
#[allow(dead_code)]
pub fn fn_kernel_fixture(name: &str) -> String {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../testdata/fn-kernel/");
    std::fs::read_to_string(format!("{path}{name}")).expect("testdata file")
}

/// Loads an `.ipynb` fixture and returns its first code cell as
/// `(cell_id, source)` — `source` joins the nbformat line-array form.
#[allow(dead_code)]
pub fn code_cell_of(fixture: &str) -> (String, String) {
    use dyn_rt_jupyter_protocol::adapters::nbformat::serde_json::SerdeJsonNotebookCodec;
    use dyn_rt_jupyter_protocol::domain::NotebookCodec;
    use dyn_rt_jupyter_protocol::domain::nb;
    use dyn_rt_reflect::as_sequence;

    let codec = SerdeJsonNotebookCodec;
    let notebook = codec
        .from_json(&fn_kernel_fixture(fixture))
        .expect("valid ipynb");
    for cell in notebook.cells().expect("cells") {
        if cell.get_str(nb::CELL_TYPE) != Some(nb::CODE) {
            continue;
        }
        let id = cell.get_str(nb::CELL_ID).unwrap_or_default().to_string();
        let source_value = cell.get(nb::SOURCE).expect("source");
        // nbformat source is either one string or an array of line strings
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

use dyn_rt_fn_kernel::adapters::registry::DefaultFnRegistry;
use dyn_rt_fn_kernel::domain::ctx::FnContext;
use dyn_rt_fn_kernel::domain::kernel::register_fn;
use dyn_rt_fn_kernel::error::FnKernelError;

/// A registry with `add` (a+b) and `double` (2*x) registered.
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

/// A registry whose `read_ctx` returns the ctx value under "answer" (or -1).
pub fn registry_with_ctx_reader() -> DefaultFnRegistry {
    let registry = registry_with_basics();
    register_fn(
        &registry,
        "read_ctx",
        |_args: &EntityMap, ctx: &FnContext| {
            let v = ctx
                .get("answer")
                .and_then(|v| v.reflect_scalar_i64())
                .unwrap_or(-1);
            Ok(box_reflect(v))
        },
    );
    registry
}

/// Builds a code cell with one toml directive tagged `uri` and `body`.
pub fn cell(uri: &str, body: &str) -> String {
    format!("```toml {uri}\n{body}\n```\n")
}

/// Builds a code cell with two toml directives.
#[allow(dead_code)]
pub fn cell2(uri1: &str, body1: &str, uri2: &str, body2: &str) -> String {
    format!("```toml {uri1}\n{body1}\n```\n\n```toml {uri2}\n{body2}\n```\n")
}

/// invoke cell for fn `name` with two value args a=20, b=22.
pub fn invoke_cell_add() -> String {
    cell(
        "dynrt://fn-kernel/invoke",
        "fn_name = \"add\"\n\n[arguments.a]\ntype = \"value\"\nvalue = 20\n\n[arguments.b]\ntype = \"value\"\nvalue = 22\n",
    )
}

/// invoke cell with an invocation arg: b = double(x=21).
pub fn invoke_cell_nested() -> String {
    cell(
        "dynrt://fn-kernel/invoke",
        "fn_name = \"add\"\n\n[arguments.a]\ntype = \"value\"\nvalue = 2\n\n[arguments.b]\ntype = \"invocation\"\nfn_name = \"double\"\n\n[arguments.b.arguments.x]\ntype = \"value\"\nvalue = 21\n",
    )
}

/// Reads the `text/plain` data of an execute_result broadcast, if present.
pub fn result_text(msg: &dyn_rt_jupyter_protocol::domain::Message) -> Option<String> {
    use dyn_rt_reflect::as_map;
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

/// Convenience: a FnKernelError string for matches.
pub fn err_kind(err: &FnKernelError) -> &'static str {
    match err {
        FnKernelError::Markdown { .. } => "Markdown",
        FnKernelError::InvokeParse { .. } => "InvokeParse",
        FnKernelError::UnknownFn { .. } => "UnknownFn",
        FnKernelError::ArgError { .. } => "ArgError",
        FnKernelError::CtxError { .. } => "CtxError",
        FnKernelError::Payload { .. } => "Payload",
        FnKernelError::FnFailed { .. } => "FnFailed",
        FnKernelError::Adapter(_) => "Adapter",
        _ => "other",
    }
}
