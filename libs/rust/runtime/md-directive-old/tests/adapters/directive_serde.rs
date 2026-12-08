//! Data-driven suite for src/adapters/directive_serde.rs (ADR 0004/0009):
//! serde (de)serialization of directive payloads into typed shapes —
//! `DirectiveExt::cast::<T>()`, `Directive::from_typed`, `to_payload` /
//! `from_payload`, `fence_of` / `fence_url_of`, `extract_first`, and the
//! `DirectiveCell` builder round-trip (build markdown -> parse -> cast back).
//!
//! The typed shape here is a LOCAL test double: each kernel defines its own
//! directive shape; md-directives only provides the machinery.

use dyn_rt_md_directive_old::adapters::directive_serde::{
    DirectiveCell, DirectiveExt, extract_first, fence_of, fence_url_of, from_payload, to_payload,
};
use dyn_rt_md_directive_old::application::DirectiveManager;
use dyn_rt_md_directive_old::domain::DirectiveKey;
use dyn_rt_test_support::{TestReport, new_test_title};
use serde::{Deserialize, Serialize};

/// A local directive shape (stands in for e.g. md-router-kernel's
/// DirectiveKernelRequest).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct TestDef {
    name: String,
    tags: Vec<String>,
    retries: i64,
}

fn sample() -> TestDef {
    TestDef {
        name: "echo".to_string(),
        tags: vec!["demo".to_string(), "local".to_string()],
        retries: 3,
    }
}

fn key(domain: &str) -> DirectiveKey {
    DirectiveKey::parse(domain).expect("valid key")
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
                let d = dyn_rt_md_directive_old::domain::Directive::from_typed(
                    key("demo.cfg"),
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
        #[cfg(feature = "json")]
        case!(
            || {
                let d = dyn_rt_md_directive_old::domain::Directive::from_typed(
                    key("demo.cfg"),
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
                let d = dyn_rt_md_directive_old::domain::Directive::from_typed(
                    key("demo.cfg"),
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
        case!(
            || {
                let raw = to_payload(&sample(), "toml").expect("to_payload");
                let back: TestDef = from_payload("toml", &raw).expect("from_payload");
                format!("{raw}|{}|{}", back.name, back.retries)
            },
            "name = \"echo\"\ntags = [\"demo\", \"local\"]\nretries = 3\n|echo|3",
            test_title = "to_payload/from_payload toml: exact payload text and round-trip"
        ),
        case!(
            || to_payload(&sample(), "nuon")
                .err()
                .map(|e| e.to_string())
                .unwrap_or_else(|| "no error".to_string()),
            "payload serialize error (nuon): unknown format (expected toml|json|yaml)",
            test_title = "unknown format in to_payload is a PayloadSerialize error, not a panic"
        ),
        case!(
            || from_payload::<TestDef>("toml", "= bad")
                .err()
                .map(|e| e.to_string().lines().next().unwrap_or("?").to_string())
                .unwrap_or_else(|| "no error".to_string()),
            "payload parse error (toml): TOML parse error at line 1, column 1",
            test_title = "invalid toml payload in from_payload is a PayloadParse error"
        ),
        case!(
            || from_payload::<TestDef>("toml", "[1, 2]")
                .err()
                .map(|e| e.to_string().lines().next().unwrap_or("?").to_string())
                .unwrap_or_else(|| "no error".to_string()),
            "payload parse error (toml): TOML parse error at line 1, column 3",
            test_title =
                "wrong-shape payload (top-level array) is a PayloadParse error, not a panic"
        ),
    ];
    let mut report = TestReport::new(
        "payload_roundtrip_cases",
        "md-directives adapters directive_serde: payload (de)serialization round-trips (src/adapters/directive_serde.rs)",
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
fn fence_cases() {
    let test_data: Vec<Case> = vec![
        case!(
            || fence_of(&key("demo.cfg"), &sample(), "toml").expect("fence_of"),
            "```toml dynrt.demo.cfg\nname = \"echo\"\ntags = [\"demo\", \"local\"]\nretries = 3\n```\n",
            test_title = "fence_of renders the spaced tag form ```toml dynrt.<key>"
        ),
        case!(
            || fence_url_of(&key("rust-fn-kernel.invoke/run"), &sample(), "toml")
                .expect("fence_url_of"),
            "```toml?dynrt=rust-fn-kernel.invoke/run\nname = \"echo\"\ntags = [\"demo\", \"local\"]\nretries = 3\n```\n",
            test_title = "fence_url_of renders the url-like tag form ```toml?dynrt=<key>"
        ),
        case!(
            || {
                let d = dyn_rt_md_directive_old::domain::Directive::from_typed(
                    key("a.b?op=run"),
                    "toml",
                    &sample(),
                )
                .expect("from_typed");
                d.to_fence()
            },
            "```toml dynrt.a.b?op=run\nname = \"echo\"\ntags = [\"demo\", \"local\"]\nretries = 3\n```\n",
            test_title = "key with query param round-trips into the fence tag"
        ),
    ];
    let mut report = TestReport::new(
        "fence_cases",
        "md-directives adapters directive_serde: fence_of / fence_url_of / Directive::to_fence (src/adapters/directive_serde.rs, src/domain.rs)",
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
fn directive_cell_cases() {
    let test_data: Vec<Case> = vec![
        case!(
            || {
                // the full round-trip: build a cell -> markdown -> parse -> cast back
                let cell = DirectiveCell::new()
                    .add(key("md-router-kernel.config"), "toml", &sample())
                    .expect("add")
                    .add_raw(
                        key("rust-fn-kernel.invoke"),
                        "toml",
                        "fn_name = \"compute\"\n",
                    );
                let markdown = cell.to_markdown();
                let manager = DirectiveManager::from_code(&markdown).expect("parse");
                let cfg: TestDef = manager
                    .get("md-router-kernel.config")
                    .expect("config directive")
                    .cast()
                    .expect("cast");
                let invoke = manager.get("rust-fn-kernel.invoke").expect("invoke");
                format!(
                    "{}|{}|{}|{}",
                    manager.len(),
                    cfg.name,
                    cfg.retries,
                    invoke.value.replace('\n', "\\n")
                )
            },
            "2|echo|3|fn_name = \"compute\"",
            test_title = "DirectiveCell build -> to_markdown -> from_code -> cast round-trips both directives"
        ),
        case!(
            || {
                let cell = DirectiveCell::new()
                    .add(key("a.b"), "toml", &sample())
                    .expect("add")
                    .add(key("c.d"), "toml", &sample())
                    .expect("add");
                cell.to_markdown()
            },
            "```toml dynrt.a.b\nname = \"echo\"\ntags = [\"demo\", \"local\"]\nretries = 3\n```\n\n```toml dynrt.c.d\nname = \"echo\"\ntags = [\"demo\", \"local\"]\nretries = 3\n```\n",
            test_title = "to_markdown joins fences with blank lines"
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
                let code = "```toml dynrt.demo.one\nname = \"a\"\ntags = []\nretries = 1\n```\n\n```toml dynrt.demo.two\nname = \"b\"\ntags = []\nretries = 2\n```\n";
                let manager = DirectiveManager::from_code(code).expect("parse");
                let first: Option<TestDef> =
                    extract_first(&manager, "demo.one").expect("extract_first");
                let missing: Option<TestDef> =
                    extract_first(&manager, "demo.nope").expect("extract_first");
                format!(
                    "{}|{}",
                    first.map(|t| t.name).unwrap_or_default(),
                    missing.is_none()
                )
            },
            "a|true",
            test_title =
                "extract_first: first exact-domain directive cast to T; absent domain -> None"
        ),
        case!(
            || {
                // fixture-driven: build a cell from the shared ipynb source,
                // re-render each directive, re-parse, and confirm the set is stable
                let (_id, source) = crate::common::code_cell_of("mixed.ipynb");
                let manager = DirectiveManager::from_code(&source).expect("parse");
                let rebuilt = DirectiveCell::from_directives(manager.directives().to_vec());
                let rebuilt = rebuilt.to_markdown();
                let reparsed = DirectiveManager::from_code(&rebuilt).expect("re-parse");
                format!(
                    "{}|{}",
                    manager.len(),
                    reparsed
                        .iter()
                        .map(|d| d.key.to_tag_string())
                        .collect::<Vec<_>>()
                        .join(";")
                )
            },
            "5|md-router-kernel.config?op=run;rust-fn-kernel.invoke/run;jsonpath-reference-provider.lookup;schema.validate;custom.exec?lang=rust",
            test_title = "ipynb fixture mixed.ipynb: extract -> re-render fences -> re-parse is stable (round-trip through markdown)"
        ),
    ];
    let mut report = TestReport::new(
        "directive_cell_cases",
        "md-directives adapters directive_serde: DirectiveCell builder + extract_first + fixture round-trip (src/adapters/directive_serde.rs)",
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
