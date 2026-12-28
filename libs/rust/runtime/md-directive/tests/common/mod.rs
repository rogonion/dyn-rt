//! Shared helpers for the md-directive test suites (ADR 0009): fixture loaders
//! reading `libs/testdata/md-directive/`.

/// Reads a shared md-directive fixture from `libs/testdata/md-directive/`
/// (ADR 0004 tier 2, shared with the TypeScript port).
pub fn fixture(name: &str) -> String {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../testdata/md-directive/"
    );
    std::fs::read_to_string(format!("{path}{name}")).expect("testdata file")
}

/// Loads an `.ipynb` fixture and returns its first code cell as
/// `(cell_id, source)` — `source` joins the nbformat line-array form.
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
    panic!("fixture {fixture_name} has no code cell");
}

/// Renders a directive as `format|uri|body?` for assertions.
pub fn render_directive(d: &dyn_rt_md_directive::domain::Directive) -> String {
    format!(
        "{}|{}|{}",
        d.format,
        d.uri.to_uri_string(),
        d.body.as_deref().unwrap_or("<none>").replace('\n', "\\n")
    )
}
