//! Data-driven suite for src/adapters/directive_serde.rs (ADR 0004/0009):
//! serde (de)serialization of directive bodies into typed shapes —
//! `DirectiveExt::cast::<T>()`, `Directive::from_typed` / `Directive::pure`,
//! `to_payload` / `from_payload`, `fence_of` / `fence_url_of`, `extract_first`,
//! and the `DirectiveCell` builder round-trip (build markdown -> parse ->
//! query -> cast back), including pure-URI directives.
//!
//! The typed shape here is a LOCAL test double: each consumer defines its own
//! directive shape; md-directive only provides the machinery.

use dyn_rt_md_directive::adapters::directive_serde::{
    DirectiveCell, DirectiveExt, extract_first, fence_of, fence_url_of, from_payload, to_payload,
};
use dyn_rt_md_directive::application::Directives;
use dyn_rt_test_support::{TestReport, new_test_title};
use dyn_rt_uri::domain::Uri;
use serde::{Deserialize, Serialize};

use crate::common::code_cell_of;

/// A local directive shape (stands in for e.g. md-router-kernel's request).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct TestDef {
    name: String,
    #[serde(default)]
    tags: Vec<String>,
    #[serde(default)]
    retries: i64,
}

fn sample() -> TestDef {
    TestDef {
        name: "echo".to_string(),
        tags: vec!["demo".to_string(), "local".to_string()],
        retries: 3,
    }
}

/// Builds a directive URI via the validating dyn-rt-uri builder.
fn uri(scheme: &str, host: &str, path: &[&str]) -> Uri {
    Uri::builder()
        .scheme(scheme)
        .authority_host(host)
        .path_segments(path)
        .build()
        .expect("valid build")
}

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

#[test]
fn payload_roundtrip_cases() {
    let test_data: Vec<Case> = vec![
        case!(
            || {
                let d = dyn_rt_md_directive::domain::Directive::from_typed(
                    uri("dynrt", "demo", &["config"]),
                    "toml",
                    &sample(),
                )
                .expect("from_typed");
                let back: TestDef = d.cast().expect("cast");
                format!("{}|{}|{}", back.name, back.tags.join(","), back.retries)
            },
            "echo|demo,local|3",
            test_title = "toml: from_typed -> cast round-trips the typed shape"
        ),
        case!(
            || {
                let raw = to_payload(&sample(), "toml").expect("to_payload");
                let back: TestDef = from_payload("toml", &raw).expect("from_payload");
                format!("{raw}|{}|{}", back.name, back.retries)
            },
            "name = \"echo\"\ntags = [\"demo\", \"local\"]\nretries = 3\n|echo|3",
            test_title = "to_payload/from_payload toml: exact body text and round-trip"
        ),
        case!(
            || {
                let d = dyn_rt_md_directive::domain::Directive::pure(
                    uri("dynrt", "demo", &["ping"]),
                    "text",
                );
                d.cast::<TestDef>()
                    .err()
                    .map(|e| e.to_string())
                    .unwrap_or_else(|| "no error".to_string())
            },
            "pure-URI directive dynrt://demo/ping has no body to read",
            test_title = "cast on a pure-URI directive is a NoBody error, not a panic"
        ),
        case!(
            || to_payload(&sample(), "nuon")
                .err()
                .map(|e| e.to_string())
                .unwrap_or_else(|| "no error".to_string()),
            "payload serialize error (nuon): unknown format (expected toml|json|yaml)",
            test_title = "unknown format in to_payload is a PayloadSerialize error"
        ),
        case!(
            || from_payload::<TestDef>("toml", "= bad")
                .err()
                .map(|e| e.to_string().lines().next().unwrap_or("?").to_string())
                .unwrap_or_else(|| "no error".to_string()),
            "payload parse error (toml): TOML parse error at line 1, column 1",
            test_title = "invalid toml body is a PayloadParse error"
        ),
        #[cfg(feature = "json")]
        case!(
            || {
                let d = dyn_rt_md_directive::domain::Directive::from_typed(
                    uri("dynrt", "demo", &["config"]),
                    "json",
                    &sample(),
                )
                .expect("from_typed");
                let back: TestDef = d.cast().expect("cast");
                format!("{}|{}|{}", back.name, back.tags.join(","), back.retries)
            },
            "echo|demo,local|3",
            test_title = "json: from_typed -> cast round-trips (json feature)"
        ),
        #[cfg(feature = "yaml")]
        case!(
            || {
                let d = dyn_rt_md_directive::domain::Directive::from_typed(
                    uri("dynrt", "demo", &["config"]),
                    "yaml",
                    &sample(),
                )
                .expect("from_typed");
                let back: TestDef = d.cast().expect("cast");
                format!("{}|{}|{}", back.name, back.tags.join(","), back.retries)
            },
            "echo|demo,local|3",
            test_title = "yaml: from_typed -> cast round-trips (yaml feature)"
        ),
    ];
    let mut report = TestReport::new(
        "payload_roundtrip_cases",
        "md-directive adapters directive_serde: body (de)serialization round-trips (src/adapters/directive_serde.rs)",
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
fn fence_and_cell_cases() {
    let test_data: Vec<Case> = vec![
        case!(
            || fence_of(&uri("dynrt", "demo", &["config"]), &sample(), "toml").expect("fence_of"),
            "```toml dynrt://demo/config\nname = \"echo\"\ntags = [\"demo\", \"local\"]\nretries = 3\n```\n",
            test_title = "fence_of renders the spaced form ```toml dynrt://…"
        ),
        case!(
            || fence_url_of(&uri("dynrt", "demo", &["invoke", "run"]), &sample(), "toml")
                .expect("fence_url_of"),
            "```toml?dynrt://demo/invoke/run\nname = \"echo\"\ntags = [\"demo\", \"local\"]\nretries = 3\n```\n",
            test_title = "fence_url_of renders the url-like form ```toml?dynrt://…"
        ),
        case!(
            || {
                // DirectiveCell round-trip: bodied + pure-URI directives in one cell
                let cell = DirectiveCell::new()
                    .add(
                        uri("dynrt", "md-router-kernel", &["config"]),
                        "toml",
                        &sample(),
                    )
                    .expect("add")
                    .add_raw(
                        uri("dynrt", "rust-fn-kernel", &["invoke"]),
                        "toml",
                        "fn_name = \"compute\"\n",
                    )
                    .add_pure(
                        Uri::builder()
                            .scheme("mailto")
                            .path_segments(&["ada@example.com"])
                            .build()
                            .unwrap(),
                        "text",
                    );
                let markdown = cell.to_markdown();
                let set = Directives::from_code(&markdown).expect("parse");
                let cfg: TestDef = set
                    .get("dynrt://md-router-kernel/config")
                    .expect("config")
                    .cast()
                    .expect("cast");
                let pure = set.get("mailto:ada@example.com").expect("pure");
                format!(
                    "{}|{}|{}|{}",
                    set.len(),
                    cfg.name,
                    set.get("dynrt://rust-fn-kernel/invoke")
                        .expect("invoke")
                        .body
                        .as_deref()
                        .unwrap_or("<none>")
                        .replace('\n', "\\n"),
                    pure.has_body()
                )
            },
            "3|echo|fn_name = \"compute\"|false",
            test_title = "DirectiveCell (add + add_raw + add_pure) -> to_markdown -> from_code -> get/cast round-trips"
        ),
        case!(
            || {
                let empty = DirectiveCell::new();
                format!("{}|{}", empty.len(), empty.is_empty())
            },
            "0|true",
            test_title = "empty DirectiveCell"
        ),
        case!(
            || {
                let (_id, source) = code_cell_of("mixed.ipynb");
                let set = Directives::from_code(&source).expect("parse");
                // extract_first casts the first target's body; pure-URI -> NoBody
                let cfg: Option<TestDef> =
                    extract_first(&set, "dynrt://md-router-kernel/config?op=run").expect("extract");
                let pure_err = extract_first::<TestDef>(&set, "mailto:ada@example.com")
                    .err()
                    .map(|e| e.to_string())
                    .unwrap_or_else(|| "no error".to_string());
                format!("{}|{}", cfg.map(|c| c.name).unwrap_or_default(), pure_err)
            },
            "rust-fn|pure-URI directive mailto:ada@example.com has no body to read",
            test_title = "fixture mixed.ipynb: extract_first casts a bodied directive; pure-URI target is a NoBody error"
        ),
        case!(
            || {
                // re-render the fixture's directives and re-parse: stable
                let (_id, source) = code_cell_of("mixed.ipynb");
                let set = Directives::from_code(&source).expect("parse");
                let rebuilt = DirectiveCell::from_directives(set.as_slice().to_vec()).to_markdown();
                let reparsed = Directives::from_code(&rebuilt).expect("reparse");
                format!(
                    "{}|{}",
                    set.len(),
                    reparsed
                        .iter()
                        .map(|d| d.uri.to_uri_string())
                        .collect::<Vec<_>>()
                        .join(";")
                )
            },
            "6|dynrt://md-router-kernel/config?op=run;dynrt://rust-fn-kernel/invoke;dynrt://reference-router-kernel/lookup;dynrt://reference-router-kernel/lookup?reference_db_type=jsonpath&op=resolve;mailto:ada@example.com;https://example.com/api/status",
            test_title = "fixture mixed.ipynb: extract -> re-render fences -> re-parse is stable"
        ),
    ];
    let mut report = TestReport::new(
        "fence_and_cell_cases",
        "md-directive adapters directive_serde: fences, DirectiveCell, extract_first, fixture round-trip (src/adapters/directive_serde.rs)",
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
