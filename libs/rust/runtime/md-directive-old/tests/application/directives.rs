//! Data-driven suite for src/application.rs + src/domain.rs parse_code_info
//! (ADR 0004/0009): the dynrt tag grammar (spaced + url-like forms, REQUIRED
//! code-block type token, URI-like domain/path/query key) and extraction of
//! directives from code-cell markdown.

use dyn_rt_md_directive_old::application::extract_directives;
use dyn_rt_md_directive_old::domain::{Directive, parse_code_info};
use dyn_rt_test_support::{TestReport, new_test_title};

struct Case {
    test_title: Option<String>,
    run: fn() -> String,
    expected: &'static str,
}

macro_rules! case {
    ($run:expr, $expected:expr $(, test_title = $title:expr)?) => {
        Case {
            test_title: None $(.or(Some($title.to_string())))?,
            run: $run,
            expected: $expected,
        }
    };
}

/// Renders extracted directives as `format|tag=value` (newlines as \\n), joined
/// by `;`.
fn render(code: &str) -> String {
    extract_directives(code)
        .expect("extract")
        .iter()
        .map(|d: &Directive| {
            format!(
                "{}|{}={}",
                d.format,
                d.key.to_tag_string(),
                d.value.replace('\n', "\\n")
            )
        })
        .collect::<Vec<_>>()
        .join(";")
}

#[test]
fn parse_code_info_cases() {
    let test_data: Vec<(&'static str, &'static str)> = vec![
        // spaced form: type token then the dynrt.<key> tag
        (
            "toml dynrt.md-router-kernel.config",
            "toml|md-router-kernel.config",
        ),
        ("json dynrt.echo", "json|echo"),
        (
            "toml dynrt.rust-fn-kernel.invoke/run",
            "toml|rust-fn-kernel.invoke/run",
        ),
        (
            "toml dynrt.md-router-kernel.config?op=run",
            "toml|md-router-kernel.config?op=run",
        ),
        (
            "rust dynrt.custom.exec?lang=rust&mode=debug",
            "rust|custom.exec?lang=rust&mode=debug",
        ),
        // url-like form: dynrt=<key> as a query param of the type token
        (
            "toml?dynrt=rust-fn-kernel.invoke",
            "toml|rust-fn-kernel.invoke",
        ),
        ("yaml?dynrt=a&x=1", "yaml|a"),
        (
            "toml?dynrt=md-router-kernel.config?op=run",
            "toml|md-router-kernel.config?op=run",
        ),
        // NOT directives: no tag, no type token, or invalid key
        ("rust", ""),
        ("toml", ""),
        ("", ""),
        ("dynrt.a.b", ""),
        ("?dynrt=a.b", ""),
        ("toml dynrt.", ""),
        ("toml dynrt.bad..", ""),
        ("toml dynrt.a//b", ""),
        ("toml dynrt.a/b c", "toml|a/b"),
    ];
    let mut report = TestReport::new(
        "parse_code_info_cases",
        "md-directives domain parse_code_info: info-string tag grammar (src/domain.rs)",
    );
    for (info, expected) in &test_data {
        report.begin_case(new_test_title!(Some(format!("info {info:?}"))));
        let got = parse_code_info(info)
            .map(|(format, key)| format!("{format}|{}", key.to_tag_string()))
            .unwrap_or_default();
        if &got != expected {
            report.fail_case(format!("expected {:?}, got {:?}", expected, got));
        }
    }
    report.finish();
}

#[test]
fn extract_cases() {
    let test_data: Vec<Case> = vec![
        case!(
            || render(
                "<!--dynrt-directive-->\n```toml dynrt.md-router-kernel.config\nname = \"rust-fn\"\ntags = [\"fn\", \"local\"]\n```\n```toml dynrt.rust-fn-kernel.invoke\nfn_name = \"compute\"\n```\n<!--dynrt-directive-->\n"
            ),
            "toml|md-router-kernel.config=name = \"rust-fn\"\\ntags = [\"fn\", \"local\"];toml|rust-fn-kernel.invoke=fn_name = \"compute\"",
            test_title = "envelope comments optional; spaced tags; document order kept"
        ),
        case!(
            || render("```toml?dynrt=rust-fn-kernel.invoke\nfn_name = \"x\"\n```\n"),
            "toml|rust-fn-kernel.invoke=fn_name = \"x\"",
            test_title = "url-like info string `toml?dynrt=<key>` tags the block"
        ),
        case!(
            || render("```toml dynrt.a.b/run?op=exec\nv = 1\n```\n"),
            "toml|a.b/run?op=exec=v = 1",
            test_title = "key with path and query survives extraction intact"
        ),
        case!(
            || render("```toml\nplain = true\n```\n"),
            "",
            test_title = "plain fenced block without dynrt tag is not a directive"
        ),
        case!(
            || render("```dynrt.no-type-here\nbare fence\n```\n"),
            "",
            test_title =
                "bare dynrt fence WITHOUT a type token is not a directive (type is required)"
        ),
        case!(
            || render("```toml dynrt.bad..\ninvalid\n```\n"),
            "",
            test_title = "invalid domain (empty label) is not a directive"
        ),
        case!(
            || render("```rust dynrt.custom.exec\nfn main() {}\n```\n"),
            "rust|custom.exec=fn main() {}",
            test_title =
                "format token is free-form, not locked to toml/json/yaml (rust code block works)"
        ),
        case!(
            || render("# just markdown\n\nno directives here\n"),
            "",
            test_title = "plain markdown cell extracts nothing"
        ),
        case!(
            || render(&crate::common::code_cell_of("mixed.ipynb").1),
            "toml|md-router-kernel.config?op=run=name = \"echo\"\\ntags = [\"demo\"];toml|rust-fn-kernel.invoke/run=fn_name = \"compute\";json|jsonpath-reference-provider.lookup={\"key\": \"$.refs.add\"};yaml|schema.validate=strict: true;rust|custom.exec?lang=rust=fn main() {}",
            test_title = "ipynb fixture mixed.ipynb: 5 directives extracted (query/path/url-like/non-data formats); plain, no-type, and invalid fences skipped"
        ),
        case!(
            || render(&crate::common::code_cell_of("no-directives.ipynb").1),
            "",
            test_title = "ipynb fixture no-directives.ipynb: no directives"
        ),
    ];
    let mut report = TestReport::new(
        "extract_cases",
        "md-directives application extract_directives over comrak markdown (src/application.rs)",
    );
    for case in &test_data {
        report.begin_case(new_test_title!(case.test_title));
        let got = (case.run)();
        if got != case.expected {
            report.fail_case(format!("expected {:?}, got {:?}", case.expected, got));
        }
    }
    report.finish();
}
