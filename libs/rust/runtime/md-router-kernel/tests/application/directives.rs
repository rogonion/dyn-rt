//! Data-driven suite for src/application/kernel/directives.rs (ADR 0004/0009):
//! extracting dyn-rt directives from code-cell markdown — envelope/kernel-
//! request comment markers, info-string-tagged fenced blocks, kernel config
//! parsing.

use dyn_rt_comrak_markdown::adapters::comrak::ComrakParser;
use dyn_rt_jupyter_server::domain::server::KernelSpec;
use dyn_rt_md_router_kernel::application::kernel::{
    extract_cell, kernel_request_of, parse_code_info, parse_comment_marker, parse_kernel_config,
    select_spec,
};
use dyn_rt_md_router_kernel::domain::kernel::DirectiveKernelRequest;
use dyn_rt_reflect::entity_map;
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

/// Renders a CellDirectives as `kernel=<format>|<raw with newlines as \n>;
/// instructions=<key>(<format>)=<value>;...`.
fn render_cell(code: &str) -> String {
    let parser = ComrakParser::new();
    let cell = extract_cell(&parser, code).expect("extract");
    let kernel = match &cell.kernel_request {
        Some(req) => format!("{}|{}", req.format, req.raw.replace('\n', "\\n")),
        None => "none".to_string(),
    };
    let instructions = cell
        .instructions
        .iter()
        .map(|d| format!("{}({})={}", d.key, d.format, d.value.replace('\n', "\\n")))
        .collect::<Vec<_>>()
        .join(";");
    format!("kernel={kernel};instructions={instructions}")
}

#[test]
fn extract_cases() {
    let test_data: Vec<Case> = vec![
        case!(
            || render_cell(
                "<!--dynrt-directive-->\n<!--dynrt-kernel-request-->\n```toml dynrt.md-router-kernel.config\nname = \"rust-fn\"\ntags = [\"fn\", \"local\"]\n```\n<!--dynrt-kernel-request-->\n```toml dynrt.rust-fn-kernel.invoke\nfn_name = \"compute\"\n```\n<!--dynrt-directive-->\n"
            ),
            "kernel=toml|name = \"rust-fn\"\\ntags = [\"fn\", \"local\"];instructions=rust-fn-kernel.invoke(toml)=fn_name = \"compute\"",
            test_title = "full directive cell: kernel config in kernel-request + instruction fence"
        ),
        case!(
            || render_cell(
                "<!--dynrt-directive-->\n```toml?dynrt=rust-fn-kernel.invoke\nfn_name = \"x\"\n```\n<!--dynrt-directive-->\n"
            ),
            "kernel=none;instructions=rust-fn-kernel.invoke(toml)=fn_name = \"x\"",
            test_title = "url-like info string `toml?dynrt=<key>` tags the block"
        ),
        case!(
            || render_cell(
                "<!--dynrt-directive-->\n```toml\nplain = true\n```\n<!--dynrt-directive-->\n"
            ),
            "kernel=none;instructions=",
            test_title = "plain fenced block without dynrt marker is not a directive"
        ),
        case!(
            || render_cell("```toml dynrt.echo\nno envelope comments at all\n```\n"),
            "kernel=none;instructions=echo(toml)=no envelope comments at all",
            test_title = "dynrt-tagged fence needs no envelope comments — the info-string tag is the determiner"
        ),
        case!(
            || render_cell("```toml dynrt.md-router-kernel.config\nname = \"x\"\n```\n"),
            "kernel=toml|name = \"x\";instructions=",
            test_title = "config fence without any comment markers is the kernel request"
        ),
        case!(
            || render_cell(
                "```toml dynrt.md-router-kernel.config\nname = \"first\"\n```\n```toml dynrt.md-router-kernel.config\nname = \"second\"\n```\n"
            ),
            "kernel=toml|name = \"first\";instructions=",
            test_title = "multiple same-tag config snippets: only the first is processed (first-come-first-serve)"
        ),
        case!(
            || render_cell(
                "<!-- dynrt-directive -->\n<!-- dynrt-kernel-request -->\n```json dynrt.md-router-kernel.config\n{\"name\": \"echo\"}\n```\n<!-- dynrt-kernel-request -->\n<!-- dynrt-directive -->\n"
            ),
            "kernel=json|{\"name\": \"echo\"};instructions=",
            test_title =
                "comment annotations are optional (inner whitespace tolerated); json format token"
        ),
        case!(
            || render_cell(
                "<!--dynrt-directive-->\n```toml dynrt.a\n1\n```\n\n```yaml dynrt.b\n2\n```\n<!--dynrt-directive-->\n"
            ),
            "kernel=none;instructions=a(toml)=1;b(yaml)=2",
            test_title = "multiple instruction directives keep document order and formats"
        ),
        case!(
            || render_cell("# just markdown\n\nno directives here\n"),
            "kernel=none;instructions=",
            test_title = "plain markdown cell extracts nothing"
        ),
        case!(
            || render_cell(&crate::common::code_cell_of("echo-by-name.ipynb").1),
            "kernel=toml|name = \"echo\"\\ntags = [\"demo\"]\\ncapabilities = [\"stream\"];instructions=echo(toml)=hello dyn-rt",
            test_title = "ipynb fixture echo-by-name.ipynb: cell source extracted from the notebook extracts config + instruction"
        ),
    ];
    let mut report = TestReport::new(
        "extract_cases",
        "md-router-kernel application directives: extract_cell over comrak markdown (src/application/kernel/directives.rs)",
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

#[test]
fn parse_code_info_cases() {
    let test_data: Vec<(&'static str, &'static str)> = vec![
        (
            "toml dynrt.md-router-kernel.config",
            "toml|md-router-kernel.config",
        ),
        ("json dynrt.echo", "json|echo"),
        (
            "toml?dynrt=rust-fn-kernel.invoke",
            "toml|rust-fn-kernel.invoke",
        ),
        ("yaml?dynrt=a&x=1", "yaml|a"),
        ("rust", ""),
        ("toml", ""),
        ("", ""),
    ];
    let mut report = TestReport::new(
        "parse_code_info_cases",
        "md-router-kernel application directives: parse_code_info (src/application/kernel/directives.rs)",
    );
    for (info, expected) in &test_data {
        report.begin_case(new_test_title!(Some(format!("info {info:?}"))));
        let got = parse_code_info(info)
            .map(|(format, key)| format!("{format}|{key}"))
            .unwrap_or_default();
        if &got != expected {
            report.fail_case(format!("expected {:?}, got {:?}", expected, got));
        }
    }
    report.finish();
}

#[test]
fn parse_comment_marker_cases() {
    let test_data: Vec<(&'static str, &'static str)> = vec![
        ("<!--dynrt-directive-->", "dynrt-directive"),
        ("<!-- dynrt-kernel-request -->", "dynrt-kernel-request"),
        ("<!--dynrt-directive -->", "dynrt-directive"),
        ("<!-- a regular comment -->", ""),
        ("text <!--dynrt-directive-->", ""),
    ];
    let mut report = TestReport::new(
        "parse_comment_marker_cases",
        "md-router-kernel application directives: parse_comment_marker (src/application/kernel/directives.rs)",
    );
    for (literal, expected) in &test_data {
        report.begin_case(new_test_title!(Some(format!("literal {literal:?}"))));
        let got = parse_comment_marker(literal).unwrap_or("");
        if got != *expected {
            report.fail_case(format!("expected {:?}, got {:?}", expected, got));
        }
    }
    report.finish();
}

#[test]
fn kernel_config_cases() {
    let test_data: Vec<Case> = vec![
        case!(
            || {
                let config = parse_kernel_config(
                    "toml",
                    "name = \"rust-fn\"\ntags = [\"fn\", \"local\"]\ncapabilities = [\"stream\"]\n",
                )
                .unwrap();
                let request = kernel_request_of(&*config, "toml", "raw").unwrap();
                format!(
                    "{}|{:?}|{:?}",
                    request.name.unwrap(),
                    request.tags,
                    request.capabilities
                )
            },
            "rust-fn|[\"fn\", \"local\"]|[\"stream\"]",
            test_title = "toml kernel config parses into name/tags/capabilities"
        ),
        case!(
            || {
                let config =
                    parse_kernel_config("json", r#"{"name": "echo", "capabilities": ["stream"]}"#)
                        .unwrap();
                let request = kernel_request_of(&*config, "json", "raw").unwrap();
                format!(
                    "{}|{:?}|{:?}",
                    request.name.unwrap(),
                    request.tags,
                    request.capabilities
                )
            },
            "echo|[]|[\"stream\"]",
            test_title = "json kernel config parses (secondary format)"
        ),
        case!(
            || {
                let config = parse_kernel_config("yaml", "name: echo\ntags:\n  - demo\n").unwrap();
                let request = kernel_request_of(&*config, "yaml", "raw").unwrap();
                format!(
                    "{}|{:?}|{:?}",
                    request.name.unwrap(),
                    request.tags,
                    request.capabilities
                )
            },
            "echo|[\"demo\"]|[]",
            test_title = "yaml kernel config parses (secondary format)"
        ),
        case!(
            || parse_kernel_config("toml", "= bad")
                .err()
                .map(|e| e.to_string().lines().next().unwrap_or("?").to_string())
                .unwrap_or_else(|| "no error".to_string()),
            "kernel config parse error (toml): deserialization failed: toml: TOML parse error at line 1, column 1",
            test_title = "invalid toml config is a ConfigParse error, not a panic"
        ),
        case!(
            || {
                let config = parse_kernel_config("json", "[1, 2]").unwrap();
                kernel_request_of(&*config, "json", "raw")
                    .err()
                    .map(|e| e.to_string())
                    .unwrap_or_else(|| "no error".to_string())
            },
            "kernel config parse error (json): kernel config is not a map/table",
            test_title = "non-map config is rejected by kernel_request_of"
        ),
    ];
    let mut report = TestReport::new(
        "kernel_config_cases",
        "md-router-kernel application directives: parse_kernel_config / kernel_request_of (src/application/kernel/directives.rs)",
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

#[test]
fn select_spec_cases() {
    let specs = vec![
        KernelSpec {
            name: "echo".to_string(),
            display_name: "Echo".to_string(),
            language: "echo".to_string(),
            metadata: entity_map! {
                "tags" => vec!["demo".to_string()],
                "capabilities" => vec!["stream".to_string()],
            },
        },
        KernelSpec {
            name: "ast".to_string(),
            display_name: "Ast".to_string(),
            language: "ast".to_string(),
            metadata: entity_map! {
                "tags" => vec!["inspect".to_string()],
            },
        },
    ];
    let req = |name: Option<&str>, tags: &[&str], caps: &[&str]| DirectiveKernelRequest {
        name: name.map(str::to_string),
        tags: tags.iter().map(|s| s.to_string()).collect(),
        capabilities: caps.iter().map(|s| s.to_string()).collect(),
        format: "toml".to_string(),
        raw: String::new(),
    };
    let test_data: Vec<(&str, DirectiveKernelRequest, &str)> = vec![
        ("name match", req(Some("echo"), &[], &[]), "echo"),
        (
            "name wins over tags",
            req(Some("ast"), &["demo"], &[]),
            "ast",
        ),
        (
            "tag match against spec metadata",
            req(None, &["demo"], &[]),
            "echo",
        ),
        ("capability match", req(None, &[], &["stream"]), "echo"),
        ("second tag", req(None, &["zzz", "inspect"], &[]), "ast"),
        ("no match", req(Some("nope"), &["zzz"], &[]), ""),
        ("empty request", req(None, &[], &[]), ""),
    ];
    let mut report = TestReport::new(
        "select_spec_cases",
        "md-router-kernel application directives: select_spec kernelspec resolution (src/application/kernel/directives.rs)",
    );
    for (title, request, expected) in &test_data {
        report.begin_case(new_test_title!(Some(title.to_string())));
        let got = select_spec(&specs, request).unwrap_or_default();
        if &got != expected {
            report.fail_case(format!("expected {:?}, got {:?}", expected, got));
        }
    }
    report.finish();
}
