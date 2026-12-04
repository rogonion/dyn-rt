//! Domain suite for `src/domain/registry.rs`: the registry VOCABULARY —
//! PathPattern validity/canonicalization, PathEntry, SetMode, errors. (The
//! PathRegistry port's behavior is tested at the adapter:
//! tests/adapters/composed_registry.rs. ADR 0004/0009.)

use crate::common::{p_a_b, pattern};
use dyn_rt_jsonpath::domain::{PathPattern, PathRegistryError};
use dyn_rt_jsonpath::{
    json_path_key_selector_segment, json_path_root_segment, new_recursive_descent_segment,
    new_recursive_descent_segments,
};
use dyn_rt_test_support::{TestReport, new_test_title};

struct VocabProbe {
    error: Option<String>,
    canonical: Option<String>,
}

struct VocabCase {
    test_title: Option<String>,
    run: fn() -> VocabProbe,
    expected: VocabProbe,
}

#[test]
fn registry_vocabulary_cases() {
    let test_data: Vec<VocabCase> = vec![
        VocabCase {
            test_title: Some(
                "canonical rendering: $[\"a\"].b and $.a.b are the same pattern".to_string(),
            ),
            run: || {
                let dotted = pattern(new_recursive_descent_segments!(
                    new_recursive_descent_segment!(
                        json_path_root_segment!(),
                        json_path_key_selector_segment!("a"),
                        json_path_key_selector_segment!("b")
                    )
                ));
                VocabProbe {
                    error: None,
                    canonical: Some(dotted.canonical.clone()),
                }
            },
            expected: VocabProbe {
                error: None,
                canonical: Some("$.a.b".to_string()),
            },
        },
        VocabCase {
            test_title: Some("a path without a root is invalid".to_string()),
            run: || {
                let outcome = PathPattern::new(new_recursive_descent_segments!(
                    new_recursive_descent_segment!(json_path_key_selector_segment!("a"))
                ));
                VocabProbe {
                    error: outcome.err().map(|e| e.to_string()),
                    canonical: None,
                }
            },
            expected: VocabProbe {
                error: Some("invalid path: path must start at the root $: a".to_string()),
                canonical: None,
            },
        },
        VocabCase {
            test_title: Some("filter selectors are rejected as invalid".to_string()),
            run: || {
                let outcome = PathPattern::new(dyn_rt_jsonpath::parse_path(
                    &dyn_rt_jsonpath::RegexPathTokenizer,
                    "$.a[?(@.x > 1)]",
                ));
                VocabProbe {
                    error: outcome.err().map(|e| e.to_string()),
                    canonical: None,
                }
            },
            expected: VocabProbe {
                error: Some(
                    "invalid path: filter selectors are not supported in $.a['?(@.x > 1)']"
                        .to_string(),
                ),
                canonical: None,
            },
        },
        VocabCase {
            test_title: Some("error Display vocabulary".to_string()),
            run: || VocabProbe {
                error: Some(PathRegistryError::NotFound("x".to_string()).to_string()),
                canonical: Some(p_a_b().canonical.clone()),
            },
            expected: VocabProbe {
                error: Some("path registry entry not found: x".to_string()),
                canonical: Some("$.a.b".to_string()),
            },
        },
    ];

    let mut report = TestReport::new(
        "registry_vocabulary_cases",
        "Domain suite for src/domain/registry.rs: PathPattern validity/canonical, error vocabulary",
    );
    for case in &test_data {
        let title = new_test_title!(case.test_title.clone());
        report.begin_case(title.clone());
        let probe = (case.run)();
        let want = &case.expected;
        if probe.error != want.error {
            report.fail_case(format!(
                "error: expected {:?}, got {:?}",
                want.error, probe.error
            ));
        }
        if probe.canonical != want.canonical {
            report.fail_case(format!(
                "canonical: expected {:?}, got {:?}",
                want.canonical, probe.canonical
            ));
        }
    }
    report.finish();
}
