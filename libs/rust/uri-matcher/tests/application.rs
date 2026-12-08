//! Data-driven suite for src/application.rs (ADR 0004/0009): structural
//! matching. The cases live in the SHARED conformance table
//! `libs/testdata/uri-matcher/patterns.json` (pattern + matches + rejects URI
//! strings), so the TypeScript port runs the same table; this suite loads it
//! and checks `matches` / `matches_str` per case in one loop. Error cases are
//! covered by tests/domain.rs and skipped here.

#[path = "common/mod.rs"]
mod common;

use dyn_rt_test_support::{TestReport, new_test_title};
use dyn_rt_uri::UriReference;
use dyn_rt_uri::application::parse;
use dyn_rt_uri_matcher::application::{matches, matches_str, parse_pattern};

use common::pattern_cases;

fn absolute_uri(input: &str) -> dyn_rt_uri::Uri {
    match parse(input).expect("test uri must parse") {
        UriReference::Absolute(uri) => uri,
        UriReference::Relative(_) => panic!("test uri must be absolute: {input:?}"),
    }
}

#[test]
fn shared_pattern_cases_match() {
    let mut report = TestReport::new(
        "shared_pattern_cases_match",
        "uri-matcher application: shared libs/testdata/uri-matcher/patterns.json — matches/matches_str per case (src/application.rs)",
    );
    for case in &pattern_cases() {
        let title = case["title"].as_str().expect("title");
        let pattern_str = case["pattern"].as_str().expect("pattern");
        if case.get("error").is_some() {
            continue; // covered by tests/domain.rs
        }
        let pattern = match parse_pattern(pattern_str) {
            Ok(pattern) => pattern,
            Err(err) => {
                report.begin_case(new_test_title!(Some(format!(
                    "{title} — pattern {pattern_str:?}"
                ))));
                report.fail_case(format!("pattern failed to parse: {err}"));
                continue;
            }
        };
        let matches_list = case["matches"].as_array().expect("matches array");
        let rejects_list = case["rejects"].as_array().expect("rejects array");
        for uri_str in matches_list.iter().chain(rejects_list.iter()) {
            let uri_str = uri_str.as_str().expect("uri str");
            report.begin_case(new_test_title!(Some(format!(
                "{title} — pattern {pattern_str:?} vs {uri_str:?}"
            ))));
            let uri = absolute_uri(uri_str);
            let should_match = matches_list.iter().any(|m| m.as_str() == Some(uri_str));
            let got = matches(&pattern, &uri);
            if got != should_match {
                report.fail_case(format!(
                    "matches: expected {should_match}, got {got} (pattern renders as {:?})",
                    pattern.to_pattern_string()
                ));
            }
            // matches_str agrees with parse_pattern + matches
            let got_str = matches_str(pattern_str, &uri).expect("matches_str");
            if got_str != should_match {
                report.fail_case(format!(
                    "matches_str: expected {should_match}, got {got_str}"
                ));
            }
        }
    }
    report.finish();
}
