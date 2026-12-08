//! Data-driven suite for src/domain.rs (ADR 0004/0009): pattern grammar
//! validation and the canonical `to_pattern_string()` re-render. The cases
//! live in the SHARED conformance table `libs/testdata/uri-matcher/patterns.json`
//! (pattern string + canonical render + typed error variant), so the
//! TypeScript port runs the same table; this suite loads it and checks
//! parse / error-variant / canonical render / re-parse equality per case.

#[path = "common/mod.rs"]
mod common;

use dyn_rt_test_support::{TestReport, new_test_title};
use dyn_rt_uri_matcher::application::parse_pattern;

use common::{error_kind, pattern_cases};

#[test]
fn shared_pattern_cases_parse_and_render() {
    let mut report = TestReport::new(
        "shared_pattern_cases_parse_and_render",
        "uri-matcher domain: shared libs/testdata/uri-matcher/patterns.json — parse_pattern / error variant / to_pattern_string / re-parse equality per case (src/domain.rs, src/application.rs::parse_pattern)",
    );
    for case in &pattern_cases() {
        let title = case["title"].as_str().expect("title");
        let pattern = case["pattern"].as_str().expect("pattern");
        report.begin_case(new_test_title!(Some(format!(
            "{title} — pattern {pattern:?}"
        ))));
        match parse_pattern(pattern) {
            Ok(tree) => {
                if let Some(expected_error) = case.get("error") {
                    report.fail_case(format!(
                        "expected error {}, but pattern parsed to {}",
                        expected_error.as_str().expect("error str"),
                        tree.to_pattern_string()
                    ));
                    continue;
                }
                let canonical = case["canonical"].as_str().unwrap_or(pattern);
                let rendered = tree.to_pattern_string();
                if rendered != canonical {
                    report.fail_case(format!(
                        "to_pattern_string: expected {canonical:?}, got {rendered:?}"
                    ));
                    continue;
                }
                // re-parsing the canonical render gives the same tree
                match parse_pattern(&rendered) {
                    Ok(again) if again == tree => {}
                    Ok(again) => report.fail_case(format!(
                        "re-parse of canonical render gave a different tree: {}",
                        again.to_pattern_string()
                    )),
                    Err(err) => report.fail_case(format!(
                        "re-parse of canonical render {rendered:?} failed: {err}"
                    )),
                }
            }
            Err(err) => {
                let expected_error = case["error"].as_str().expect("error field on error case");
                let got_kind = error_kind(&err);
                if got_kind != expected_error {
                    report.fail_case(format!(
                        "error variant: expected {expected_error}, got {got_kind} ({err})"
                    ));
                }
            }
        }
    }
    report.finish();
}
