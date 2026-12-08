//! Data-driven suite for src/domain/builder.rs (ADR 0004/0009): the validating
//! Uri::builder() — setters validate with the grammar validators, build()
//! composes, and build -> to_uri_string -> parse round-trips.

use dyn_rt_test_support::{TestReport, new_test_title};
use dyn_rt_uri::application::{parse, render};
use dyn_rt_uri::domain::{Uri, UriReference};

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

/// build -> render -> reparse -> render again; reports `ok::<render>` (stable)
/// or `err::<display>` / `unstable::<a>!=<b>`.
fn build_roundtrip(build: fn() -> Result<Uri, dyn_rt_uri::error::UriError>) -> String {
    match build() {
        Err(err) => format!("err:{err}"),
        Ok(uri) => {
            let once = uri.to_uri_string();
            match parse(&once) {
                Ok(UriReference::Absolute(again)) if again == uri => format!("ok:{once}"),
                Ok(other) => format!("unstable:{once}!={}", render(&other)),
                Err(err) => format!("unstable: reparse failed: {err} ({once:?})"),
            }
        }
    }
}

#[test]
fn builder_cases() {
    let test_data: Vec<Case> = vec![
        case!(
            || build_roundtrip(|| {
                Uri::builder()
                    .scheme("dynrt")
                    .authority_host("md-router-kernel")
                    .path_segments(&["config"])
                    .query_param("op", "run")
                    .build()
            }),
            "ok:dynrt://md-router-kernel/config?op=run",
            test_title = "scheme + reg-name host + path + query param"
        ),
        case!(
            || build_roundtrip(|| {
                Uri::builder()
                    .scheme("dynrt")
                    .userinfo("user:pw")
                    .authority_host("host")
                    .port(8080)
                    .path_segments(&["a", "b"])
                    .fragment("sec")
                    .build()
            }),
            "ok:dynrt://user:pw@host:8080/a/b#sec",
            test_title = "userinfo + port + multi-segment path + fragment"
        ),
        case!(
            || build_roundtrip(|| {
                Uri::builder()
                    .scheme("mailto")
                    .path_segments(&["ada@example.com"])
                    .build()
            }),
            "ok:mailto:ada@example.com",
            test_title = "no authority: path becomes rootless (opaque form)"
        ),
        case!(
            || build_roundtrip(|| {
                Uri::builder()
                    .scheme("dynrt")
                    .ipv6_str("fe80::1%25eth0")
                    .path_segments(&["x"])
                    .build()
            }),
            "ok:dynrt://[fe80::1%25eth0]/x",
            test_title = "IPv6 host with zone id"
        ),
        case!(
            || build_roundtrip(|| {
                Uri::builder()
                    .scheme("http")
                    .authority_host("192.168.0.1")
                    .port_str("8080")
                    .build()
            }),
            "ok:http://192.168.0.1:8080",
            test_title = "dotted-quad host becomes Host::Ipv4; empty path stays empty"
        ),
        case!(
            || build_roundtrip(|| {
                Uri::builder()
                    .scheme("dynrt")
                    .authority_host("h")
                    .query_param("q", "a b&c=d")
                    .build()
            }),
            "ok:dynrt://h?q=a%20b%26c%3Dd",
            test_title =
                "query values are pct-encoded where the charset disallows the char (space, &, =)"
        ),
        case!(
            || build_roundtrip(|| Uri::builder().scheme("1bad").authority_host("h").build()),
            "err:invalid scheme: \"1bad\"",
            test_title = "invalid scheme recorded at the setter, returned by build()"
        ),
        case!(
            || build_roundtrip(|| Uri::builder().authority_host("h").build()),
            "err:invalid scheme: \"\"",
            test_title = "missing scheme is an error at build()"
        ),
        case!(
            || build_roundtrip(|| {
                Uri::builder()
                    .scheme("dynrt")
                    .authority_host("h")
                    .port_str("8a")
                    .build()
            }),
            "err:invalid port (not *DIGIT): \"8a\"",
            test_title = "invalid port"
        ),
        case!(
            || build_roundtrip(|| {
                Uri::builder()
                    .scheme("dynrt")
                    .path_segments(&["a b"])
                    .build()
            }),
            "err:invalid path: \"a b\"",
            test_title = "invalid path segment (space)"
        ),
        case!(
            || build_roundtrip(|| { Uri::builder().scheme("dynrt").userinfo("u").build() }),
            "err:invalid authority: \"Some(\\\"u\\\")@None:None\"",
            test_title = "userinfo without host is an authority error"
        ),
    ];
    let mut report = TestReport::new(
        "builder_cases",
        "uri domain builder: Uri::builder() validating construction + round-trip (src/domain/builder.rs)",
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
