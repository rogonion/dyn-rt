//! Data-driven suite for src/application/kernel/directives.rs (ADR 0004/0009):
//! extracting dyn-rt directives from code-cell markdown via the comrak
//! post-processor loop.

use dyn_rt_comrak_markdown::adapters::comrak::ComrakParser;
use dyn_rt_super_kernel::application::kernel::{
    directive_value, directives_map, extract_directives, parse_comment_directive,
};
use dyn_rt_test_support::{TestReport, new_test_title};

struct Case {
    test_title: Option<String>,
    code: &'static str,
    expected: &'static str,
}

macro_rules! case {
    ($code:expr, $expected:expr $(, test_title = $title:expr)?) => {
        Case {
            test_title: None $(.or(Some($title.to_string())))?,
            code: $code,
            expected: $expected,
        }
    };
}

/// Runs extraction and renders the directives as `key=value;key=value`.
fn run(code: &str) -> String {
    let parser = ComrakParser::new();
    let directives = extract_directives(&parser, code).expect("extract");
    directives
        .iter()
        .map(|d| format!("{}={}", d.key, d.value))
        .collect::<Vec<_>>()
        .join(";")
}

#[test]
fn extract_cases() {
    let test_data: Vec<Case> = vec![
        case!(
            "<!-- dynrt:kernel rust-fn -->\n\n# Title\n",
            "kernel=rust-fn",
            test_title = "html block comment directive"
        ),
        case!(
            "Some text <!-- dynrt:echo hello world --> trailing text\n",
            "echo=hello world",
            test_title = "inline html comment directive, value keeps inner spaces"
        ),
        case!(
            "```dynrt.args\n{\"x\": 1}\n```\n",
            "args={\"x\": 1}",
            test_title = "fenced dynrt.<key> block, literal is the value"
        ),
        case!(
            "<!-- dynrt:kernel echo -->\n\n```dynrt.args\na=1\nb=2\n```\n",
            "kernel=echo;args=a=1\nb=2",
            test_title = "comment + fenced block, document order preserved"
        ),
        case!(
            "<!-- a regular comment -->\n\n```rust\nfn main() {}\n```\n",
            "",
            test_title = "non-dynrt comments and code blocks are ignored"
        ),
        case!(
            "```dynrt\nplain info string without dot\n```\n",
            "",
            test_title = "info string 'dynrt' without dot is not a directive"
        ),
        case!(
            "<!-- dynrt:flag -->\n",
            "flag=",
            test_title = "directive with empty value"
        ),
        case!(
            "<!--   dynrt:kernel    echo   -->\n",
            "kernel=echo",
            test_title = "extra whitespace around key and value is trimmed"
        ),
        case!(
            "- item one\n- item <!-- dynrt:echo from-list -->\n",
            "echo=from-list",
            test_title = "directive inside a list item (nested node)"
        ),
        case!(
            "> quote <!-- dynrt:echo from-quote -->\n",
            "echo=from-quote",
            test_title = "directive inside a blockquote"
        ),
        case!(
            "<!-- dynrt:args a b c -->\n",
            "args=a b c",
            test_title = "value keeps all words after the key"
        ),
        case!(
            "```dynrt.toml\n[section]\nkey = 1\n```\n",
            "toml=[section]\nkey = 1",
            test_title = "multi-line fenced value keeps its lines"
        ),
    ];
    let mut report = TestReport::new(
        "extract_cases",
        "super-kernel application directives: extract_directives over comrak markdown (src/application/kernel/directives.rs)",
    );
    for case in &test_data {
        report.begin_case(new_test_title!(case.test_title));
        let got = run(case.code);
        if got != case.expected {
            report.fail_case(format!("expected {:?}, got {:?}", case.expected, got));
        }
    }
    report.finish();
}

#[test]
fn map_and_value_cases() {
    let test_data: Vec<(&'static str, &'static str, &'static str)> = vec![
        (
            "repeated key: last wins in the map and in directive_value",
            "<!-- dynrt:kernel echo -->\n<!-- dynrt:kernel rust-fn -->\n",
            "rust-fn|rust-fn",
        ),
        (
            "single key: map and directive_value agree",
            "<!-- dynrt:kernel echo -->\n",
            "echo|echo",
        ),
    ];
    let mut report = TestReport::new(
        "map_and_value_cases",
        "super-kernel application directives: directives_map / directive_value last-wins (src/application/kernel/directives.rs)",
    );
    for (title, code, expected) in &test_data {
        report.begin_case(new_test_title!(Some(title.to_string())));
        let parser = ComrakParser::new();
        let directives = extract_directives(&parser, code).expect("extract");
        let map = directives_map(&directives);
        let got = format!(
            "{}|{}",
            map.get_str("kernel").unwrap_or("<missing>"),
            directive_value(&directives, "kernel").unwrap_or("<missing>")
        );
        if &got != expected {
            report.fail_case(format!("expected {:?}, got {:?}", expected, got));
        }
    }
    report.finish();
}

#[test]
fn parse_comment_cases() {
    let test_data: Vec<(&'static str, &'static str)> = vec![
        ("<!-- dynrt:kernel echo -->", "kernel=echo"),
        ("<!-- dynrt:flag -->", "flag="),
        ("<!-- other x -->", ""),
        ("not a comment", ""),
        ("<!-- dynrt: -->", ""),
    ];
    let mut report = TestReport::new(
        "parse_comment_cases",
        "super-kernel application directives: parse_comment_directive (src/application/kernel/directives.rs)",
    );
    for (literal, expected) in &test_data {
        report.begin_case(new_test_title!(Some(format!("literal {literal:?}"))));
        let got = parse_comment_directive(literal)
            .map(|d| format!("{}={}", d.key, d.value))
            .unwrap_or_default();
        if &got != expected {
            report.fail_case(format!("expected {:?}, got {:?}", expected, got));
        }
    }
    report.finish();
}
