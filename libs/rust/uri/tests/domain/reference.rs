//! Data-driven suite for src/domain/reference.rs (ADR 0004/0009): Uri /
//! RelativeRef / UriReference tree renderers (section 5.3 recomposition).

use dyn_rt_test_support::{TestReport, new_test_title};
use dyn_rt_uri::domain::{Authority, Host, Path, RelativeRef, Uri, UriReference};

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
fn uri_render_cases() {
    let test_data: Vec<Case> = vec![
        case!(
            || Uri {
                scheme: "dynrt".to_string(),
                authority: Some(Authority {
                    userinfo: None,
                    host: Host::RegName("md-router-kernel".to_string()),
                    port: None,
                }),
                path: Path::Abempty(vec!["config".to_string()]),
                query: Some("op=run".to_string()),
                fragment: None,
            }
            .to_uri_string(),
            "dynrt://md-router-kernel/config?op=run",
            test_title =
                "Uri::to_uri_string recomposes scheme://authority/path?query (section 5.3)"
        ),
        case!(
            || Uri {
                scheme: "mailto".to_string(),
                authority: None,
                path: Path::Rootless(vec!["ada@example.com".to_string()]),
                query: None,
                fragment: None,
            }
            .to_uri_string(),
            "mailto:ada@example.com",
            test_title = "Uri::to_uri_string renders an opaque (no-authority) URI"
        ),
        case!(
            || Uri {
                scheme: "dynrt".to_string(),
                authority: None,
                path: Path::Empty,
                query: None,
                fragment: None,
            }
            .to_uri_string(),
            "dynrt:",
            test_title = "Uri with path-empty renders scheme only"
        ),
        case!(
            || RelativeRef {
                authority: Some(Authority {
                    userinfo: None,
                    host: Host::RegName("example.com".to_string()),
                    port: None,
                }),
                path: Path::Abempty(vec!["p".to_string()]),
                query: Some("q".to_string()),
                fragment: Some("f".to_string()),
            }
            .to_uri_string(),
            "//example.com/p?q#f",
            test_title = "RelativeRef::to_uri_string recomposes //authority/path?query#fragment"
        ),
        case!(
            || UriReference::Absolute(Uri {
                scheme: "https".to_string(),
                authority: Some(Authority {
                    userinfo: None,
                    host: Host::RegName("example.com".to_string()),
                    port: None,
                }),
                path: Path::Abempty(vec!["docs".to_string(), "page".to_string()]),
                query: Some("lang=en".to_string()),
                fragment: Some("section".to_string()),
            })
            .to_uri_string(),
            "https://example.com/docs/page?lang=en#section",
            test_title = "UriReference::Absolute delegates to Uri"
        ),
    ];
    let mut report = TestReport::new(
        "uri_render_cases",
        "uri domain reference: Uri / RelativeRef / UriReference to_uri_string (src/domain/reference.rs)",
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
