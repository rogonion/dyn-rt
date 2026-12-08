//! Data-driven suite for src/application.rs (ADR 0004/0009): extraction
//! (DirectiveCollector -> Directives) over inline markdown and the shared
//! libs/testdata/md-directive/*.ipynb fixtures, and the Iterator-first query
//! surface (iter/search/by_*/get + HOFs).

#[path = "common/mod.rs"]
mod common;

use dyn_rt_md_directive::application::{Directives, extract};
use dyn_rt_md_directive::domain::DirectiveQuery;
use dyn_rt_test_support::{TestReport, new_test_title};

use common::{code_cell_of, render_directive};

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

/// Renders a Directives set as `format|uri|body` lines joined by `;`.
fn render_set(code: &str) -> String {
    extract(code)
        .expect("extract")
        .as_slice()
        .iter()
        .map(render_directive)
        .collect::<Vec<_>>()
        .join(";")
}

#[test]
fn extract_cases() {
    let test_data: Vec<Case> = vec![
        case!(
            || render_set(
                "```toml dynrt://md-router-kernel/config?op=run\nname = \"rust-fn\"\n```\n\n```toml dynrt://rust-fn-kernel/invoke\nfn_name = \"compute\"\n```\n"
            ),
            "toml|dynrt://md-router-kernel/config?op=run|name = \"rust-fn\";toml|dynrt://rust-fn-kernel/invoke|fn_name = \"compute\"",
            test_title = "spaced tags, document order, bodies kept"
        ),
        case!(
            || render_set(
                "```toml?dynrt://reference-router-kernel/lookup\nreference_db_type = \"jsonpath\"\n```\n"
            ),
            "toml|dynrt://reference-router-kernel/lookup|reference_db_type = \"jsonpath\"",
            test_title = "url-like form ```toml?dynrt://… tags the block"
        ),
        case!(
            || render_set("```text dynrt://reference-router-kernel/lookup?op=resolve\n```\n"),
            "text|dynrt://reference-router-kernel/lookup?op=resolve|<none>",
            test_title = "empty literal = pure-URI directive (body None)"
        ),
        case!(
            || render_set(
                "```text mailto:ada@example.com\n```\n\n```json https://example.com/api/status\n```\n"
            ),
            "text|mailto:ada@example.com|<none>;json|https://example.com/api/status|<none>",
            test_title =
                "non-dynrt schemes (mailto opaque, https) are directives too — scheme-agnostic"
        ),
        case!(
            || render_set("```toml\nplain = true\n```\n"),
            "",
            test_title = "plain fence (no URI tag) is not a directive"
        ),
        case!(
            || render_set("```dynrt://no-format/x\nbody\n```\n"),
            "",
            test_title = "bare URI fence WITHOUT a format token is not a directive"
        ),
        case!(
            || render_set("# just markdown\n\nno fences\n"),
            "",
            test_title = "plain markdown extracts nothing"
        ),
        case!(
            || render_set(&code_cell_of("mixed.ipynb").1),
            "toml|dynrt://md-router-kernel/config?op=run|name = \"rust-fn\"\\ntags = [\"fn\", \"local\"];toml|dynrt://rust-fn-kernel/invoke|fn_name = \"compute\";toml|dynrt://reference-router-kernel/lookup|reference_db_type = \"jsonpath\";text|dynrt://reference-router-kernel/lookup?reference_db_type=jsonpath&op=resolve|<none>;text|mailto:ada@example.com|<none>;json|https://example.com/api/status|<none>",
            test_title = "fixture mixed.ipynb: 6 directives (bodies + pure-URI, url-like, non-dynrt); plain and no-format fences skipped"
        ),
        case!(
            || render_set(&code_cell_of("no-directives.ipynb").1),
            "",
            test_title = "fixture no-directives.ipynb: nothing"
        ),
    ];
    let mut report = TestReport::new(
        "extract_cases",
        "md-directive application extract over comrak markdown (src/application.rs)",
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

const MIXED: &str = "```toml dynrt://md-router-kernel/config?op=run\nname = \"echo\"\n```\n\n```toml dynrt://rust-fn-kernel/invoke\nfn_name = \"compute\"\n```\n\n```toml?dynrt://reference-router-kernel/lookup\nreference_db_type = \"jsonpath\"\n```\n\n```text dynrt://reference-router-kernel/lookup?op=resolve\n```\n\n```text mailto:ada@example.com\n```\n";

fn mixed() -> Directives {
    Directives::from_code(MIXED).expect("parse")
}

/// Renders an iterator of directives as `format|uri` joined by `;`.
fn tags<'a>(iter: impl Iterator<Item = &'a dyn_rt_md_directive::domain::Directive>) -> String {
    iter.map(|d| format!("{}|{}", d.format, d.uri.to_uri_string()))
        .collect::<Vec<_>>()
        .join(";")
}

#[test]
fn iterator_first_query_cases() {
    let test_data: Vec<Case> = vec![
        case!(
            || {
                let set = mixed();
                format!("{}|{}", set.len(), set.is_empty())
            },
            "5|false",
            test_title = "len/is_empty over the mixed cell"
        ),
        case!(
            || tags(mixed().iter()),
            "toml|dynrt://md-router-kernel/config?op=run;toml|dynrt://rust-fn-kernel/invoke;toml|dynrt://reference-router-kernel/lookup;text|dynrt://reference-router-kernel/lookup?op=resolve;text|mailto:ada@example.com",
            test_title = "iter() yields ALL directives in document order"
        ),
        case!(
            || mixed()
                .get("dynrt://reference-router-kernel/lookup")
                .map(render_directive)
                .unwrap_or_default(),
            "toml|dynrt://reference-router-kernel/lookup|reference_db_type = \"jsonpath\"",
            test_title = "get(uri): first target match (query/body are data — the bodied lookup wins over the pure one)"
        ),
        case!(
            || mixed()
                .get("mailto:ada@example.com")
                .map(render_directive)
                .unwrap_or_default(),
            "text|mailto:ada@example.com|<none>",
            test_title = "get works for opaque (non-hierarchical) URIs"
        ),
        case!(
            || tags(mixed().by_scheme("dynrt")),
            "toml|dynrt://md-router-kernel/config?op=run;toml|dynrt://rust-fn-kernel/invoke;toml|dynrt://reference-router-kernel/lookup;text|dynrt://reference-router-kernel/lookup?op=resolve",
            test_title = "by_scheme filters by URI scheme"
        ),
        case!(
            || tags(mixed().by_authority_prefix("reference-router-kernel")),
            "toml|dynrt://reference-router-kernel/lookup;text|dynrt://reference-router-kernel/lookup?op=resolve",
            test_title = "by_authority_prefix matches the lookup address (both flavors)"
        ),
        case!(
            || tags(mixed().by_path("invoke")),
            "toml|dynrt://rust-fn-kernel/invoke",
            test_title = "by_path matches single-segment path"
        ),
        case!(
            || tags(mixed().by_query("op", Some("resolve"))),
            "text|dynrt://reference-router-kernel/lookup?op=resolve",
            test_title = "by_query reads URI query params (percent-decoded)"
        ),
        case!(
            || tags(mixed().by_format("text")),
            "text|dynrt://reference-router-kernel/lookup?op=resolve;text|mailto:ada@example.com",
            test_title = "by_format selects by code-block type"
        ),
        case!(
            || tags(mixed().with_body(false)),
            "text|dynrt://reference-router-kernel/lookup?op=resolve;text|mailto:ada@example.com",
            test_title = "with_body(false) = pure-URI directives only"
        ),
        case!(
            || tags(
                mixed().search(
                    &DirectiveQuery::new()
                        .scheme("dynrt")
                        .authority_prefix("reference-router-kernel")
                        .has_body(true)
                )
            ),
            "toml|dynrt://reference-router-kernel/lookup",
            test_title = "combined search: scheme + authority_prefix + has_body"
        ),
        case!(
            || {
                let set = mixed();
                // Iterator HOFs directly on a query result: filter/map/count/find/reduce/next
                let toml_count = set
                    .by_scheme("dynrt")
                    .filter(|d| d.format == "toml")
                    .count();
                let uris: Vec<String> = set.iter().map(|d| d.uri.to_uri_string()).collect();
                let found = set
                    .iter()
                    .find(|d| d.uri.scheme == "mailto")
                    .map(|d| d.uri.to_uri_string())
                    .unwrap_or_default();
                let bodies: usize = set
                    .iter()
                    .map(|d| d.body.as_deref().map(str::len).unwrap_or(0))
                    .reduce(|a, b| a + b)
                    .unwrap_or(0);
                let mut it = set.with_body(false);
                let first_pure = it.next().map(|d| d.uri.to_uri_string()).unwrap_or_default();
                format!(
                    "{toml_count}|{}|{found}|{bodies}|{first_pure}",
                    uris.join(",")
                )
            },
            "3|dynrt://md-router-kernel/config?op=run,dynrt://rust-fn-kernel/invoke,dynrt://reference-router-kernel/lookup,dynrt://reference-router-kernel/lookup?op=resolve,mailto:ada@example.com|mailto:ada@example.com|62|dynrt://reference-router-kernel/lookup?op=resolve",
            test_title = "HOFs on query results: filter/count/map/find/reduce/next"
        ),
    ];
    let mut report = TestReport::new(
        "iterator_first_query_cases",
        "md-directive application Directives: iter/search/by_*/get + Iterator HOFs (src/application.rs)",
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
fn body_reflect_cases() {
    let test_data: Vec<(&'static str, &'static str)> = vec![
        (
            "```toml dynrt://a/b\nname = \"echo\"\nretries = 3\n```\n",
            "echo|3|true",
        ),
        ("```text dynrt://a/b?op=run\n```\n", "<none>|-|false"),
    ];
    let mut report = TestReport::new(
        "body_reflect_cases",
        "md-directive application Directive::body_reflect: body parsed as its declared format via reflect deser helpers; None for pure-URI (src/application.rs)",
    );
    for (code, expected) in &test_data {
        report.begin_case(new_test_title!(Some(format!("code {code:?}"))));
        let set = extract(code).expect("extract");
        let d = &set.as_slice()[0];
        let got = match d.body_reflect().expect("body_reflect") {
            Some(tree) => {
                let map = dyn_rt_reflect::as_map(&*tree).expect("map");
                let name = map
                    .reflect_get(&dyn_rt_reflect::box_reflect("name".to_string()))
                    .and_then(|v| v.reflect_scalar_string())
                    .unwrap_or("<none>".to_string());
                let retries = map
                    .reflect_get(&dyn_rt_reflect::box_reflect("retries".to_string()))
                    .and_then(|v| v.reflect_scalar_i64())
                    .map(|n| n.to_string())
                    .unwrap_or("-".to_string());
                format!("{name}|{retries}|{}", d.has_body())
            }
            None => format!("<none>|-|{}", d.has_body()),
        };
        if got != *expected {
            report.fail_case(format!("expected {:?}, got {:?}", expected, got));
        }
    }
    report.finish();
}
