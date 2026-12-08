//! Data-driven suite for src/application.rs DirectiveManager / DirectiveIter /
//! DirectiveQuery (ADR 0004/0009): the stateful directive set of one code cell —
//! structured queries (domain, domain prefix, path, query params, format) and
//! the Iterator HOFs (filter/map/reduce/find/count/first/next).

use dyn_rt_md_directive_old::application::{DirectiveManager, extract_directives};
use dyn_rt_md_directive_old::domain::{Directive, DirectiveQuery};
use dyn_rt_reflect::{as_map, box_reflect};
use dyn_rt_test_support::{TestReport, new_test_title};

/// A mixed cell exercising every query dimension.
const MIXED: &str = "```toml dynrt.md-router-kernel.config?op=run\nname = \"echo\"\n```\n\n```toml dynrt.rust-fn-kernel.invoke/run\nfn_name = \"compute\"\n```\n\n```json?dynrt=jsonpath-reference-provider.lookup\n{\"key\": \"$.refs.add\"}\n```\n\n```yaml dynrt.schema.validate\nstrict: true\n```\n\n```toml dynrt.md-router-kernel.config\nname = \"second\"\n```\n";

fn manager() -> DirectiveManager {
    DirectiveManager::from_code(MIXED).expect("parse")
}

/// Renders an iterator of directives as `format|tag` joined by `;`.
fn tags<'a>(iter: impl Iterator<Item = &'a Directive>) -> String {
    iter.map(|d| format!("{}|{}", d.format, d.key.to_tag_string()))
        .collect::<Vec<_>>()
        .join(";")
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
fn manager_query_cases() {
    let test_data: Vec<Case> = vec![
        case!(
            || {
                let m = manager();
                format!("{}|{}", m.len(), m.is_empty())
            },
            "5|false",
            test_title = "len/is_empty over the mixed cell"
        ),
        case!(
            || tags(manager().iter()),
            "toml|md-router-kernel.config?op=run;toml|rust-fn-kernel.invoke/run;json|jsonpath-reference-provider.lookup;yaml|schema.validate;toml|md-router-kernel.config",
            test_title = "iter() yields ALL directives in document order"
        ),
        case!(
            || tags(manager().search(&DirectiveQuery::new().domain("md-router-kernel.config"))),
            "toml|md-router-kernel.config?op=run;toml|md-router-kernel.config",
            test_title = "exact domain matches both config directives regardless of query"
        ),
        case!(
            || manager()
                .get("schema.validate")
                .map(|d| d.value.clone())
                .unwrap_or_default(),
            "strict: true",
            test_title = "get(domain) returns the first exact-domain hit"
        ),
        case!(
            || manager().get("nope").is_none().to_string(),
            "true",
            test_title = "get of unknown domain is None"
        ),
        case!(
            || tags(manager().by_domain_prefix("md-router-kernel")),
            "toml|md-router-kernel.config?op=run;toml|md-router-kernel.config",
            test_title = "by_domain_prefix matches dot-label prefix, not substring"
        ),
        case!(
            || tags(manager().by_domain_prefix("md")),
            "",
            test_title = "by_domain_prefix does not match a partial label (md != md-router-kernel)"
        ),
        case!(
            || tags(manager().by_path("run")),
            "toml|rust-fn-kernel.invoke/run",
            test_title = "by_path matches path [\"run\"]"
        ),
        case!(
            || tags(manager().by_query("op", Some("run"))),
            "toml|md-router-kernel.config?op=run",
            test_title = "by_query with value matches ?op=run"
        ),
        case!(
            || tags(manager().by_query("op", None)),
            "toml|md-router-kernel.config?op=run",
            test_title = "by_query without value matches param presence"
        ),
        case!(
            || tags(manager().by_format("toml")),
            "toml|md-router-kernel.config?op=run;toml|rust-fn-kernel.invoke/run;toml|md-router-kernel.config",
            test_title =
                "by_format selects only the toml-typed directives (format is a search dimension)"
        ),
        case!(
            || tags(manager().by_format("json")),
            "json|jsonpath-reference-provider.lookup",
            test_title = "by_format(\"json\") selects the url-like json directive"
        ),
        case!(
            || tags(
                manager().search(
                    &DirectiveQuery::new()
                        .domain_prefix("md-router-kernel")
                        .format("toml")
                        .param("op", Some("run"))
                )
            ),
            "toml|md-router-kernel.config?op=run",
            test_title = "combined query: prefix + format + param compose"
        ),
        case!(
            || {
                let m = manager();
                // Iterator HOFs: count, filter, map, find, first, reduce
                let total = m.iter().count();
                let toml_count = m.iter().filter(|d| d.format == "toml").count();
                let domains: Vec<String> = m.iter().map(|d| d.key.domain.clone()).collect();
                let found = m
                    .iter()
                    .find(|d| d.key.domain == "schema.validate")
                    .map(|d| d.format.clone())
                    .unwrap_or_default();
                let first = m
                    .iter()
                    .next()
                    .map(|d| d.key.domain.clone())
                    .unwrap_or_default();
                let total_len: usize = m
                    .iter()
                    .map(|d| d.value.len())
                    .reduce(|a, b| a + b)
                    .unwrap_or(0);
                format!(
                    "{total}|{toml_count}|{}|{found}|{first}|{total_len}",
                    domains.join(",")
                )
            },
            "5|3|md-router-kernel.config,rust-fn-kernel.invoke,jsonpath-reference-provider.lookup,schema.validate,md-router-kernel.config|yaml|md-router-kernel.config|80",
            test_title = "Iterator HOFs: count/filter/map/find/first/reduce over iter()"
        ),
        case!(
            || {
                // next() advances a held iterator (stateful iteration)
                let m = manager();
                let mut it = m.by_format("toml");
                let first = it.next().map(|d| d.key.to_tag_string()).unwrap_or_default();
                let second = it.next().map(|d| d.key.to_tag_string()).unwrap_or_default();
                format!("{first};{second}")
            },
            "md-router-kernel.config?op=run;rust-fn-kernel.invoke/run",
            test_title = "next() advances a filtered iterator one directive at a time"
        ),
        case!(
            || {
                let empty = DirectiveManager::from_code("# nothing\n").expect("parse");
                format!("{}|{}", empty.len(), empty.is_empty())
            },
            "0|true",
            test_title = "manager over a directive-free cell is empty"
        ),
        case!(
            || {
                let (_id, source) = crate::common::code_cell_of("mixed.ipynb");
                let m = DirectiveManager::from_code(&source).expect("parse");
                tags(m.by_format("toml"))
            },
            "toml|md-router-kernel.config?op=run;toml|rust-fn-kernel.invoke/run",
            test_title =
                "ipynb fixture mixed.ipynb: by_format(\"toml\") over the notebook cell source"
        ),
    ];
    let mut report = TestReport::new(
        "manager_query_cases",
        "md-directives application DirectiveManager queries + Iterator HOFs (src/application.rs)",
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
fn as_reflect_cases() {
    let test_data: Vec<(&'static str, &'static str)> = vec![
        (
            "```toml dynrt.demo.cfg\nname = \"echo\"\nretries = 3\n```\n",
            "echo|3",
        ),
        (
            "```toml dynrt.demo.cfg\nname = \"a\"\n```\n```toml dynrt.demo.other\nname = \"b\"\n```\n",
            "a|-;b|-",
        ),
    ];
    let mut report = TestReport::new(
        "as_reflect_cases",
        "md-directives application Directive::as_reflect: payload parsed as its declared format via reflect deser helpers (src/application.rs)",
    );
    for (code, expected) in &test_data {
        report.begin_case(new_test_title!(Some(format!("code {code:?}"))));
        let directives = extract_directives(code).expect("extract");
        let got = directives
            .iter()
            .map(|d| {
                let tree = d.as_reflect().expect("as_reflect");
                let map = as_map(&*tree).expect("map");
                let name = map
                    .reflect_get(&box_reflect("name".to_string()))
                    .and_then(|v| v.reflect_scalar_string())
                    .unwrap_or("?".to_string());
                let retries = map
                    .reflect_get(&box_reflect("retries".to_string()))
                    .and_then(|v| v.reflect_scalar_i64())
                    .map(|n| n.to_string())
                    .unwrap_or("-".to_string());
                format!("{name}|{retries}")
            })
            .collect::<Vec<_>>()
            .join(";");
        if got != *expected {
            report.fail_case(format!("expected {:?}, got {:?}", expected, got));
        }
    }
    report.finish();
}
