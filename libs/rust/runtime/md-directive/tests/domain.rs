//! Data-driven suite for src/domain.rs (ADR 0004/0009): parse_code_info (the
//! info-string grammar: required format token + absolute-URI tag, spaced and
//! url-like forms, any scheme), Directive::is / to_fence / to_fence_url, and
//! DirectiveQuery::matches.

// the domain suite doesn't read fixtures; the loader helpers are used by the
// application/adapters suites
#[allow(dead_code)]
#[path = "common/mod.rs"]
mod common;

use dyn_rt_md_directive::domain::{Directive, DirectiveQuery, parse_code_info};
use dyn_rt_test_support::{TestReport, new_test_title};

fn parse_info(info: &str) -> String {
    parse_code_info(info)
        .map(|(format, uri)| format!("{format}|{}", uri.to_uri_string()))
        .unwrap_or_default()
}

#[test]
fn parse_code_info_cases() {
    let test_data: Vec<(&'static str, &'static str)> = vec![
        // spaced form: format token then the absolute URI
        (
            "toml dynrt://md-router-kernel/config",
            "toml|dynrt://md-router-kernel/config",
        ),
        (
            "toml dynrt://md-router-kernel/config?op=run",
            "toml|dynrt://md-router-kernel/config?op=run",
        ),
        (
            "toml dynrt://rust-fn-kernel/invoke/run",
            "toml|dynrt://rust-fn-kernel/invoke/run",
        ),
        // any scheme tags: https, mailto (opaque)
        (
            "json https://example.com/api/status",
            "json|https://example.com/api/status",
        ),
        ("text mailto:ada@example.com", "text|mailto:ada@example.com"),
        // url-like form: the whole URI after the first '?'
        (
            "toml?dynrt://rust-fn-kernel/invoke",
            "toml|dynrt://rust-fn-kernel/invoke",
        ),
        (
            "toml?dynrt://reference-router-kernel/lookup?op=run&db=jsonpath",
            "toml|dynrt://reference-router-kernel/lookup?op=run&db=jsonpath",
        ),
        ("yaml?https://example.com/x", "yaml|https://example.com/x"),
        // NOT directives: no format token, no absolute URI, plain info strings
        ("dynrt://md-router-kernel/config", ""), // bare URI fence: format REQUIRED
        ("rust", ""),
        ("toml", ""),
        ("", ""),
        ("toml relative/path", ""),   // relative ref is not a tag
        ("toml //host/path", ""),     // network-path relative ref is not absolute
        ("toml dynrt=old-style", ""), // no scheme colon
    ];
    let mut report = TestReport::new(
        "parse_code_info_cases",
        "md-directive domain parse_code_info: info-string grammar (src/domain.rs)",
    );
    for (info, expected) in &test_data {
        report.begin_case(new_test_title!(Some(format!("info {info:?}"))));
        let got = parse_info(info);
        if &got != expected {
            report.fail_case(format!("expected {:?}, got {:?}", expected, got));
        }
    }
    report.finish();
}

#[test]
fn directive_render_and_identity_cases() {
    let test_data: Vec<(&'static str, &'static str, &'static str)> = vec![
        // (info, to_fence render of a directive built from info + body, is() check)
        (
            "toml dynrt://md-router-kernel/config?op=run",
            "```toml?dynrt://md-router-kernel/config?op=run\nname = \"x\"\n```\n",
            "dynrt://md-router-kernel/config",
        ),
        (
            "toml?dynrt://rust-fn-kernel/invoke",
            "```toml?dynrt://rust-fn-kernel/invoke\nfn_name = \"f\"\n```\n",
            "dynrt://rust-fn-kernel/invoke?x=1", // query is data, not identity
        ),
        (
            "text mailto:ada@example.com",
            "```text?mailto:ada@example.com\n```\n", // pure-URI: no body line
            "mailto:ada@example.com",
        ),
    ];
    let mut report = TestReport::new(
        "directive_render_and_identity_cases",
        "md-directive domain Directive::to_fence/to_fence_url/is (src/domain.rs)",
    );
    for (info, expected_fence_url, is_target) in &test_data {
        report.begin_case(new_test_title!(Some(format!("info {info:?}"))));
        let (format, uri) = parse_code_info(info).expect("parses");
        let body = if info.starts_with("text mailto") {
            None
        } else {
            Some(if info.contains("invoke") {
                "fn_name = \"f\"".to_string()
            } else {
                "name = \"x\"".to_string()
            })
        };
        let d = Directive { uri, format, body };
        let url_fence = d.to_fence_url();
        let is_ok = d.is(is_target);
        let got = format!("{url_fence}|{is_ok}");
        let expected = format!("{expected_fence_url}|true");
        if got != expected {
            report.fail_case(format!("expected {:?}, got {:?}", expected, got));
        }
    }
    report.finish();
}

#[test]
fn query_matches_cases() {
    // builds a directive from (info, body) and checks query.matches
    let mk = |info: &str, body: Option<&str>| {
        let (format, uri) = parse_code_info(info).expect("parses");
        Directive {
            uri,
            format,
            body: body.map(str::to_string),
        }
    };
    let d_config = mk(
        "toml dynrt://md-router-kernel/config?op=run",
        Some("name = \"x\""),
    );
    let d_invoke = mk(
        "toml dynrt://rust-fn-kernel/invoke",
        Some("fn_name = \"f\""),
    );
    let d_pure_lookup = mk(
        "text dynrt://reference-router-kernel/lookup?op=resolve",
        None,
    );
    let d_mailto = mk("text mailto:ada@example.com", None);

    let test_data: Vec<(&str, DirectiveQuery, bool)> = vec![
        ("scheme dynrt", DirectiveQuery::new().scheme("dynrt"), true),
        ("scheme https", DirectiveQuery::new().scheme("https"), false),
        (
            "authority exact",
            DirectiveQuery::new().authority("md-router-kernel"),
            true,
        ),
        (
            "authority_prefix md-router-kernel",
            DirectiveQuery::new().authority_prefix("md-router-kernel"),
            true,
        ),
        (
            "authority_prefix partial label md",
            DirectiveQuery::new().authority_prefix("md"),
            false,
        ),
        ("path config", DirectiveQuery::new().path("config"), true),
        ("path invoke", DirectiveQuery::new().path("invoke"), false),
        ("format toml", DirectiveQuery::new().format("toml"), true),
        ("format text", DirectiveQuery::new().format("text"), false),
        ("has_body true", DirectiveQuery::new().has_body(true), true),
        (
            "has_body false",
            DirectiveQuery::new().has_body(false),
            false,
        ),
        (
            "param op=run",
            DirectiveQuery::new().param("op", Some("run")),
            true,
        ),
        (
            "param op=exec",
            DirectiveQuery::new().param("op", Some("exec")),
            false,
        ),
        (
            "param present op",
            DirectiveQuery::new().param("op", None),
            true,
        ),
        (
            "composed scheme+path+format",
            DirectiveQuery::new()
                .scheme("dynrt")
                .path("config")
                .format("toml"),
            true,
        ),
    ];
    let mut report = TestReport::new(
        "query_matches_cases",
        "md-directive domain DirectiveQuery::matches over a config directive (src/domain.rs)",
    );
    for (title, query, expected) in &test_data {
        report.begin_case(new_test_title!(Some(title.to_string())));
        let got = query.matches(&d_config);
        if got != *expected {
            report.fail_case(format!("expected {expected}, got {got}"));
        }
    }
    // pure-URI + non-dynrt directives
    let extra: Vec<(&str, &Directive, DirectiveQuery, bool)> = vec![
        (
            "pure lookup has_body(false) matches",
            &d_pure_lookup,
            DirectiveQuery::new().has_body(false),
            true,
        ),
        (
            "pure lookup param op=resolve matches",
            &d_pure_lookup,
            DirectiveQuery::new().param("op", Some("resolve")),
            true,
        ),
        (
            "mailto scheme matches mailto directive",
            &d_mailto,
            DirectiveQuery::new().scheme("mailto"),
            true,
        ),
        (
            "invoke directive is not config path",
            &d_invoke,
            DirectiveQuery::new().path("config"),
            false,
        ),
    ];
    for (title, d, query, expected) in &extra {
        report.begin_case(new_test_title!(Some(title.to_string())));
        let got = query.matches(d);
        if got != *expected {
            report.fail_case(format!("expected {expected}, got {got}"));
        }
    }
    report.finish();
}
